//! Built-in GitHub Device Flow OAuth, Windows DPAPI encrypted token storage,
//! and an experimental Pages publisher used only by the local mock tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(test)]
use base64::Engine as _;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::commands::fusion_studio::{
    new_background_command, StudioDeployGithubPagesReport, StudioDeployGithubPagesRequest,
    StudioProgressEvent,
};
#[cfg(test)]
use crate::commands::fusion_studio::validate_github_deploy_inputs;
use crate::commands::{lock_app_store, AppState};
use crate::fusion_source::errors::{ErrorCode, FusionError};
use crate::fusion_source::fs_safety;

pub const DEFAULT_GITHUB_OAUTH_CLIENT_ID: &str = match option_env!("FUSION_GITHUB_CLIENT_ID") {
    Some(id) if !id.is_empty() => id,
    _ => "Ov23linH9wBF9aYnUcgY",
};
pub const GITHUB_CLIENT_ID_CONFIG_KEY: &str = "studio_github_client_id";
const GITHUB_TOKEN_FILE: &str = "studio-github-auth.dpapi";
const GITHUB_OAUTH_BASE: &str = "https://github.com";
const GITHUB_API_BASE: &str = "https://api.github.com";
const DPAPI_ENTROPY: &[u8] = b"fusion-launcher-studio-github-v1";
#[cfg(test)]
const MAX_DEPLOY_FILES: usize = 500;
#[cfg(test)]
const MAX_DEPLOY_FILE_BYTES: u64 = 45 * 1024 * 1024;
#[cfg(test)]
const MAX_DEPLOY_TOTAL_BYTES: u64 = 100 * 1024 * 1024;
const MAX_SECRET_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GithubAuthSource {
    Oauth,
    GhCli,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioGithubStatus {
    pub gh_available: bool,
    pub git_available: bool,
    pub authenticated: bool,
    pub login: Option<String>,
    pub auth_source: GithubAuthSource,
    pub oauth_client_id: Option<String>,
    pub detail: Option<String>,
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioGithubDeviceStartRequest {
    pub client_id: Option<String>,
    #[serde(default = "default_true")]
    pub open_browser: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioGithubDeviceStartReport {
    pub client_id: String,
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioGithubDevicePollRequest {
    pub client_id: Option<String>,
    pub device_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioGithubDevicePollReport {
    pub status: String,
    pub login: Option<String>,
    pub interval: Option<u64>,
    pub detail: Option<String>,
}

#[cfg(windows)]
mod win_dpapi {
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    struct OwnedDataBlob(DataBlob);

    impl Drop for OwnedDataBlob {
        fn drop(&mut self) {
            if !self.0.pb_data.is_null() {
                unsafe {
                    LocalFree(self.0.pb_data.cast());
                }
                self.0.pb_data = ptr::null_mut();
            }
        }
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *const c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *const c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    pub fn protect(plaintext: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let len_u32 = u32::try_from(plaintext.len()).map_err(|_| "Secret exceeds u32 length.")?;
        let entropy_len =
            u32::try_from(entropy.len()).map_err(|_| "Entropy exceeds u32 length.")?;
        let input_blob = DataBlob {
            cb_data: len_u32,
            pb_data: plaintext.as_ptr().cast_mut(),
        };
        let entropy_blob = DataBlob {
            cb_data: entropy_len,
            pb_data: entropy.as_ptr().cast_mut(),
        };
        let mut out_blob = OwnedDataBlob(DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        });
        let ok = unsafe {
            CryptProtectData(
                &input_blob,
                ptr::null(),
                &entropy_blob,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob.0,
            )
        };
        if ok == 0 || out_blob.0.pb_data.is_null() {
            return Err(format!(
                "CryptProtectData failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let slice =
            unsafe { std::slice::from_raw_parts(out_blob.0.pb_data, out_blob.0.cb_data as usize) };
        Ok(slice.to_vec())
    }

    pub fn unprotect(ciphertext: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let len_u32 =
            u32::try_from(ciphertext.len()).map_err(|_| "Ciphertext exceeds u32 length.")?;
        let entropy_len =
            u32::try_from(entropy.len()).map_err(|_| "Entropy exceeds u32 length.")?;
        let input_blob = DataBlob {
            cb_data: len_u32,
            pb_data: ciphertext.as_ptr().cast_mut(),
        };
        let entropy_blob = DataBlob {
            cb_data: entropy_len,
            pb_data: entropy.as_ptr().cast_mut(),
        };
        let mut out_blob = OwnedDataBlob(DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        });
        let ok = unsafe {
            CryptUnprotectData(
                &input_blob,
                ptr::null_mut(),
                &entropy_blob,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob.0,
            )
        };
        if ok == 0 || out_blob.0.pb_data.is_null() {
            return Err(format!(
                "CryptUnprotectData failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let slice =
            unsafe { std::slice::from_raw_parts(out_blob.0.pb_data, out_blob.0.cb_data as usize) };
        Ok(slice.to_vec())
    }
}

pub fn protect_secret(plaintext: &[u8]) -> Result<Vec<u8>, FusionError> {
    if plaintext.is_empty() || plaintext.len() > MAX_SECRET_BYTES {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Secret payload length is out of range.",
        ));
    }
    #[cfg(windows)]
    {
        win_dpapi::protect(plaintext, DPAPI_ENTROPY)
            .map_err(|msg| FusionError::new(ErrorCode::Io, msg))
    }
    #[cfg(not(windows))]
    {
        Ok(plaintext.to_vec())
    }
}

pub fn unprotect_secret(ciphertext: &[u8]) -> Result<Vec<u8>, FusionError> {
    if ciphertext.is_empty() || ciphertext.len() > MAX_SECRET_BYTES {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Encrypted secret length is out of range.",
        ));
    }
    #[cfg(windows)]
    {
        win_dpapi::unprotect(ciphertext, DPAPI_ENTROPY)
            .map_err(|msg| FusionError::new(ErrorCode::Io, msg))
    }
    #[cfg(not(windows))]
    {
        Ok(ciphertext.to_vec())
    }
}

fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join(GITHUB_TOKEN_FILE)
}

pub fn save_oauth_token(data_dir: &Path, token: &str) -> Result<(), FusionError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "GitHub access token cannot be empty.",
        ));
    }
    fs_safety::ensure_directory(data_dir)?;
    let encrypted = protect_secret(trimmed.as_bytes())?;
    fs_safety::atomic_write(&token_path(data_dir), &encrypted)
}

pub fn load_oauth_token(data_dir: &Path) -> Result<Option<String>, FusionError> {
    let path = token_path(data_dir);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return Ok(None);
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Refusing to read unsafe GitHub credential file.",
        ));
    }
    if meta.len() > MAX_SECRET_BYTES as u64 {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "GitHub credential file exceeds size limit.",
        ));
    }
    let raw = fs::read(&path).map_err(|e| fs_safety::io_error("Read credential", &path, e))?;
    let plain = unprotect_secret(&raw)?;
    let token = String::from_utf8(plain)
        .map_err(|_| FusionError::new(ErrorCode::InvalidManifest, "Corrupted token encoding."))?;
    let trimmed = token.trim().to_owned();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed))
    }
}

pub fn clear_oauth_token(data_dir: &Path) -> Result<(), FusionError> {
    let path = token_path(data_dir);
    if fs::symlink_metadata(&path).is_ok() {
        fs::remove_file(&path)
            .map_err(|e| fs_safety::io_error("Remove GitHub credential", &path, e))?;
    }
    Ok(())
}

pub fn validate_client_id(raw: &str) -> Result<String, FusionError> {
    let trimmed = raw.trim();
    let valid = (8..=64).contains(&trimmed.len())
        && !trimmed.starts_with('.')
        && !trimmed.ends_with('.')
        && !trimmed.contains("..")
        && trimmed
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b'.'));
    if !valid {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "GitHub OAuth Client ID must be 8–64 characters using letters, digits, '.', '_' or '-'.",
        ));
    }
    Ok(trimmed.to_owned())
}

pub fn resolve_oauth_client_id(
    state: &AppState,
    explicit: Option<&str>,
) -> Result<Option<String>, FusionError> {
    if let Some(raw) = explicit.map(str::trim).filter(|v| !v.is_empty()) {
        let valid = validate_client_id(raw)?;
        if let Ok(store) = lock_app_store(state) {
            let _ = store.set_config(GITHUB_CLIENT_ID_CONFIG_KEY, &valid);
        }
        return Ok(Some(valid));
    }
    if let Ok(store) = lock_app_store(state) {
        if let Ok(Some(saved)) = store.get_config(GITHUB_CLIENT_ID_CONFIG_KEY) {
            if let Ok(valid) = validate_client_id(&saved) {
                return Ok(Some(valid));
            }
        }
    }
    if let Ok(valid) = validate_client_id(DEFAULT_GITHUB_OAUTH_CLIENT_ID) {
        return Ok(Some(valid));
    }
    Ok(None)
}

pub fn stored_oauth_client_id(state: &AppState) -> Option<String> {
    if let Ok(store) = lock_app_store(state) {
        if let Ok(Some(saved)) = store.get_config(GITHUB_CLIENT_ID_CONFIG_KEY) {
            if let Ok(valid) = validate_client_id(&saved) {
                return Some(valid);
            }
        }
    }
    validate_client_id(DEFAULT_GITHUB_OAUTH_CLIENT_ID).ok()
}

fn build_http_client(base_url: &str) -> Result<reqwest::Client, FusionError> {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .user_agent(crate::net::HTTP_USER_AGENT);
    if base_url.starts_with("http://127.0.0.1:") || base_url.starts_with("http://localhost:") {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))
}

fn open_github_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://github.com/") {
        return Err("Refusing to open non-GitHub URL.".to_owned());
    }
    #[cfg(windows)]
    {
        new_background_command("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(windows))]
    {
        new_background_command("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn github_api_error_message(body: &[u8], status: u16) -> String {
    if let Ok(val) = serde_json::from_slice::<Value>(body) {
        if let Some(msg) = val.get("message").and_then(|v| v.as_str()) {
            let trimmed = msg.trim();
            if !trimmed.is_empty() {
                return format!("GitHub API HTTP {status}: {trimmed}");
            }
        }
    }
    format!("GitHub API returned HTTP {status}.")
}

enum UserFetchOutcome {
    Authenticated(String),
    Unauthorized,
    Error(String),
}

async fn fetch_authenticated_login(
    client: &reqwest::Client,
    api_base: &str,
    token: &str,
) -> UserFetchOutcome {
    let endpoint = format!("{}/user", api_base.trim_end_matches('/'));
    let response = match client
        .get(&endpoint)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(error) => return UserFetchOutcome::Error(format!("GitHub API unreachable: {error}")),
    };
    let status = response.status().as_u16();
    if status == 401 {
        return UserFetchOutcome::Unauthorized;
    }
    let Ok(bytes) = response.bytes().await else {
        return UserFetchOutcome::Error(format!("Failed reading GitHub API HTTP {status} body."));
    };
    if status != 200 {
        return UserFetchOutcome::Error(github_api_error_message(&bytes, status));
    }
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(val) => match val.get("login").and_then(|v| v.as_str()) {
            Some(login) if !login.trim().is_empty() => {
                UserFetchOutcome::Authenticated(login.trim().to_owned())
            }
            _ => UserFetchOutcome::Error("GitHub /user response missing login.".to_owned()),
        },
        Err(_) => UserFetchOutcome::Error("Invalid JSON from GitHub /user.".to_owned()),
    }
}

fn probe_gh_cli_token() -> (bool, bool, Option<String>) {
    let git_available = new_background_command("git")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success());
    let gh_available = new_background_command("gh")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success());
    if !gh_available {
        return (false, git_available, None);
    }
    let token = match new_background_command("gh")
        .args(["auth", "token"])
        .output()
    {
        Ok(out) if out.status.success() => {
            let trimmed = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
        _ => None,
    };
    (true, git_available, token)
}

pub struct ResolvedGithubAuth {
    pub gh_available: bool,
    pub git_available: bool,
    pub auth_source: GithubAuthSource,
    pub login: Option<String>,
    pub token: Option<String>,
    pub detail: Option<String>,
}

pub async fn resolve_github_auth_at(
    api_base: &str,
    data_dir: &Path,
    allow_gh_cli: bool,
) -> ResolvedGithubAuth {
    let client = match build_http_client(api_base) {
        Ok(c) => c,
        Err(error) => {
            return ResolvedGithubAuth {
                gh_available: false,
                git_available: false,
                auth_source: GithubAuthSource::None,
                login: None,
                token: None,
                detail: Some(error.message),
            };
        }
    };

    let (gh_available, git_available, gh_token) = if allow_gh_cli {
        tokio::task::spawn_blocking(probe_gh_cli_token)
            .await
            .unwrap_or((false, false, None))
    } else {
        (false, false, None)
    };

    let mut oauth_detail = None;
    match load_oauth_token(data_dir) {
        Ok(Some(token)) => match fetch_authenticated_login(&client, api_base, &token).await {
            UserFetchOutcome::Authenticated(login) => {
                return ResolvedGithubAuth {
                    gh_available,
                    git_available,
                    auth_source: GithubAuthSource::Oauth,
                    login: Some(login),
                    token: Some(token),
                    detail: None,
                };
            }
            UserFetchOutcome::Unauthorized => {
                let _ = clear_oauth_token(data_dir);
            }
            UserFetchOutcome::Error(err) => {
                oauth_detail = Some(err);
            }
        },
        Ok(None) => {}
        Err(err) => {
            let _ = clear_oauth_token(data_dir);
            oauth_detail = Some(err.message);
        }
    }

    if let Some(token) = gh_token {
        match fetch_authenticated_login(&client, api_base, &token).await {
            UserFetchOutcome::Authenticated(login) => {
                return ResolvedGithubAuth {
                    gh_available,
                    git_available,
                    auth_source: GithubAuthSource::GhCli,
                    login: Some(login),
                    token: Some(token),
                    detail: None,
                };
            }
            UserFetchOutcome::Unauthorized => {
                oauth_detail = Some("GitHub CLI session token expired.".to_owned());
            }
            UserFetchOutcome::Error(err) => {
                oauth_detail = oauth_detail.or(Some(err));
            }
        }
    }

    ResolvedGithubAuth {
        gh_available,
        git_available,
        auth_source: GithubAuthSource::None,
        login: None,
        token: None,
        detail: oauth_detail,
    }
}

pub async fn studio_github_status_with_state(state: &AppState) -> StudioGithubStatus {
    let resolved = resolve_github_auth_at(GITHUB_API_BASE, &state.data_dir, true).await;
    StudioGithubStatus {
        gh_available: resolved.gh_available,
        git_available: resolved.git_available,
        authenticated: resolved.login.is_some(),
        login: resolved.login,
        auth_source: resolved.auth_source,
        oauth_client_id: stored_oauth_client_id(state),
        detail: resolved.detail,
    }
}

pub async fn github_device_start_at(
    oauth_base: &str,
    client_id: &str,
    open_browser: bool,
) -> Result<StudioGithubDeviceStartReport, FusionError> {
    let clean_client_id = validate_client_id(client_id)?;
    let client = build_http_client(oauth_base)?;
    let form_body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &clean_client_id)
        .append_pair("scope", "public_repo")
        .finish();
    let endpoint = format!("{}/login/device/code", oauth_base.trim_end_matches('/'));
    let response = client
        .post(&endpoint)
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await
        .map_err(|error| {
            FusionError::new(
                ErrorCode::Network,
                format!("Failed to start GitHub login: {error}"),
            )
        })?;
    let status = response.status().as_u16();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))?;
    if status != 200 {
        return Err(FusionError::new(
            ErrorCode::Network,
            github_api_error_message(&bytes, status),
        ));
    }
    let val: Value = serde_json::from_slice(&bytes).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Invalid GitHub device code response: {error}"),
        )
    })?;
    if let Some(err_code) = val.get("error").and_then(|v| v.as_str()) {
        let desc = val
            .get("error_description")
            .and_then(|v| v.as_str())
            .unwrap_or(err_code);
        return Err(FusionError::new(ErrorCode::Network, desc.to_owned()));
    }
    let device_code = val
        .get("device_code")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidJson,
                "GitHub response missing device_code.",
            )
        })?
        .to_owned();
    let user_code = val
        .get("user_code")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            FusionError::new(ErrorCode::InvalidJson, "GitHub response missing user_code.")
        })?
        .to_owned();
    let verification_uri = val
        .get("verification_uri")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|uri| {
            uri.starts_with("https://github.com/")
                || (oauth_base.starts_with("http://127.0.0.1:") && uri.starts_with(oauth_base))
        })
        .ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidUri,
                "GitHub response returned an untrusted verification_uri.",
            )
        })?
        .to_owned();
    let expires_in = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(900);
    let interval = val
        .get("interval")
        .and_then(|v| v.as_u64())
        .unwrap_or(5)
        .max(1);

    if open_browser && verification_uri.starts_with("https://github.com/") {
        let _ = open_github_url(&verification_uri);
    }

    Ok(StudioGithubDeviceStartReport {
        client_id: clean_client_id,
        device_code,
        user_code,
        verification_uri,
        expires_in,
        interval,
    })
}

pub async fn github_device_poll_at(
    oauth_base: &str,
    api_base: &str,
    data_dir: &Path,
    client_id: &str,
    device_code: &str,
) -> Result<StudioGithubDevicePollReport, FusionError> {
    let clean_client_id = validate_client_id(client_id)?;
    let clean_device_code = device_code.trim();
    if clean_device_code.is_empty() || clean_device_code.len() > 256 {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Invalid GitHub device code.",
        ));
    }
    let client = build_http_client(oauth_base)?;
    let form_body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &clean_client_id)
        .append_pair("device_code", clean_device_code)
        .append_pair("grant_type", "urn:ietf:params:oauth:grant-type:device_code")
        .finish();
    let endpoint = format!(
        "{}/login/oauth/access_token",
        oauth_base.trim_end_matches('/')
    );
    let response = client
        .post(&endpoint)
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await
        .map_err(|error| {
            FusionError::new(
                ErrorCode::Network,
                format!("Failed to poll GitHub login: {error}"),
            )
        })?;
    let status = response.status().as_u16();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))?;
    if status != 200 {
        return Err(FusionError::new(
            ErrorCode::Network,
            github_api_error_message(&bytes, status),
        ));
    }
    let val: Value = serde_json::from_slice(&bytes).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Invalid GitHub token poll response: {error}"),
        )
    })?;

    if let Some(token) = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let api_client = if api_base == oauth_base {
            client.clone()
        } else {
            build_http_client(api_base)?
        };
        let login = match fetch_authenticated_login(&api_client, api_base, token).await {
            UserFetchOutcome::Authenticated(login) => login,
            UserFetchOutcome::Unauthorized => {
                return Err(FusionError::new(
                    ErrorCode::Network,
                    "GitHub rejected the newly issued access token.",
                ));
            }
            UserFetchOutcome::Error(msg) => {
                return Err(FusionError::new(ErrorCode::Network, msg));
            }
        };
        save_oauth_token(data_dir, token)?;
        return Ok(StudioGithubDevicePollReport {
            status: "authorized".to_owned(),
            login: Some(login),
            interval: None,
            detail: None,
        });
    }

    let err = val
        .get("error")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let detail = val
        .get("error_description")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let next_interval = val.get("interval").and_then(|v| v.as_u64());
    match err {
        "authorization_pending" => Ok(StudioGithubDevicePollReport {
            status: "pending".to_owned(),
            login: None,
            interval: next_interval,
            detail,
        }),
        "slow_down" => Ok(StudioGithubDevicePollReport {
            status: "slow_down".to_owned(),
            login: None,
            interval: Some(next_interval.unwrap_or(10)),
            detail,
        }),
        "expired_token" => Ok(StudioGithubDevicePollReport {
            status: "expired".to_owned(),
            login: None,
            interval: None,
            detail,
        }),
        "access_denied" => Ok(StudioGithubDevicePollReport {
            status: "denied".to_owned(),
            login: None,
            interval: None,
            detail,
        }),
        other => Err(FusionError::new(
            ErrorCode::Network,
            detail.unwrap_or_else(|| format!("GitHub OAuth error: {other}")),
        )),
    }
}

pub async fn studio_github_device_start_with_state(
    request: StudioGithubDeviceStartRequest,
    state: &AppState,
) -> Result<StudioGithubDeviceStartReport, FusionError> {
    let client_id =
        resolve_oauth_client_id(state, request.client_id.as_deref())?.ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidManifest,
                "GitHub OAuth Client ID is required to sign in via browser.",
            )
        })?;
    github_device_start_at(GITHUB_OAUTH_BASE, &client_id, request.open_browser).await
}

pub async fn studio_github_device_poll_with_state(
    request: StudioGithubDevicePollRequest,
    state: &AppState,
) -> Result<StudioGithubDevicePollReport, FusionError> {
    let client_id =
        resolve_oauth_client_id(state, request.client_id.as_deref())?.ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidManifest,
                "GitHub OAuth Client ID is required.",
            )
        })?;
    github_device_poll_at(
        GITHUB_OAUTH_BASE,
        GITHUB_API_BASE,
        &state.data_dir,
        &client_id,
        &request.device_code,
    )
    .await
}

pub fn studio_github_logout_with_state(state: &AppState) -> Result<(), FusionError> {
    clear_oauth_token(&state.data_dir)
}

#[cfg(test)]
fn collect_site_files_recursive(
    root: &Path,
    prefix: &str,
    depth: usize,
    total_bytes: &mut u64,
    out: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), FusionError> {
    if depth > 20 {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Site directory nesting exceeds safety limit.",
        ));
    }
    let mut entries: Vec<_> = fs::read_dir(root)
        .map_err(|e| fs_safety::io_error("Read site directory", root, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| fs_safety::io_error("Read site entry", root, e))?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| fs_safety::io_error("Inspect site entry", &path, e))?;
        if meta.file_type().is_symlink() {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                format!(
                    "Refusing to deploy symlink inside site/: {}",
                    path.display()
                ),
            ));
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if meta.is_dir() {
            collect_site_files_recursive(&path, &rel, depth + 1, total_bytes, out)?;
        } else if meta.is_file() {
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".pem") || lower.ends_with(".key") {
                return Err(FusionError::new(
                    ErrorCode::InvalidPath,
                    format!(
                        "Refusing to deploy private key file inside site/: {}",
                        path.display()
                    ),
                ));
            }
            if out.len() >= MAX_DEPLOY_FILES {
                return Err(FusionError::new(
                    ErrorCode::TransferLimitExceeded,
                    "Site exceeds 500-file deployment limit.",
                ));
            }
            if meta.len() > MAX_DEPLOY_FILE_BYTES {
                return Err(FusionError::new(
                    ErrorCode::TransferLimitExceeded,
                    format!("File '{}' exceeds 45 MiB GitHub Pages file limit.", rel),
                ));
            }
            *total_bytes = total_bytes.saturating_add(meta.len());
            if *total_bytes > MAX_DEPLOY_TOTAL_BYTES {
                return Err(FusionError::new(
                    ErrorCode::TransferLimitExceeded,
                    "Site exceeds 100 MiB total GitHub API deployment limit.",
                ));
            }
            let bytes =
                fs::read(&path).map_err(|e| fs_safety::io_error("Read site file", &path, e))?;
            out.push((rel, bytes));
        }
    }
    Ok(())
}

#[cfg(test)]
fn collect_site_files(abs_site: &Path) -> Result<Vec<(String, Vec<u8>)>, FusionError> {
    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    collect_site_files_recursive(abs_site, "", 0, &mut total_bytes, &mut files)?;
    if !files.iter().any(|(path, _)| path == ".nojekyll") {
        files.push((".nojekyll".to_owned(), Vec::new()));
    }
    Ok(files)
}

#[cfg(test)]
async fn github_json_request(
    client: &reqwest::Client,
    method: reqwest::Method,
    url: &str,
    token: &str,
    body: Option<&Value>,
) -> Result<(u16, Vec<u8>), FusionError> {
    let mut req = client
        .request(method, url)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(AUTHORIZATION, format!("Bearer {token}"));
    if let Some(json_body) = body {
        req = req.json(json_body);
    }
    let response = req.send().await.map_err(|error| {
        FusionError::new(
            ErrorCode::Network,
            format!("GitHub API request failed: {error}"),
        )
    })?;
    let status = response.status().as_u16();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))?;
    Ok((status, bytes.to_vec()))
}

#[cfg(test)]
fn parse_sha_field(bytes: &[u8], context: &str) -> Result<String, FusionError> {
    let val: Value = serde_json::from_slice(bytes).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Invalid GitHub {context} JSON: {error}"),
        )
    })?;
    val.get("sha")
        .and_then(|v| v.as_str())
        .filter(|v| !v.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidJson,
                format!("GitHub {context} response missing sha."),
            )
        })
}

#[cfg(test)]
async fn deploy_site_via_github_api_at<F>(
    request: StudioDeployGithubPagesRequest,
    api_base: &str,
    data_dir: &Path,
    allow_gh_cli: bool,
    mut on_progress: F,
) -> Result<StudioDeployGithubPagesReport, FusionError>
where
    F: FnMut(StudioProgressEvent),
{
    const TOTAL_STEPS: usize = 4;
    let mut current_step = 1usize;
    let emit = |callback: &mut F, stage: &str, step_index: usize, detail: Option<String>| {
        callback(StudioProgressEvent {
            operation: "deploy_github_pages".to_owned(),
            stage: stage.to_owned(),
            step_index,
            total_steps: TOTAL_STEPS,
            detail,
        });
    };

    emit(&mut on_progress, "preparing", current_step, None);
    let outcome: Result<StudioDeployGithubPagesReport, FusionError> = async {
        let trimmed_site = request.site_dir.trim();
        if trimmed_site.is_empty() {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                "Published site directory is required.",
            ));
        }
        let (abs_site, owner, repo) =
            validate_github_deploy_inputs(Path::new(trimmed_site), &request.owner, &request.repo)?;
        let files = collect_site_files(&abs_site)?;

        let auth = resolve_github_auth_at(api_base, data_dir, allow_gh_cli).await;
        let token = auth.token.ok_or_else(|| {
            FusionError::new(
                ErrorCode::Network,
                auth.detail
                    .unwrap_or_else(|| "Sign in to GitHub before publishing.".to_owned()),
            )
        })?;
        let client = build_http_client(api_base)?;
        let api_root = api_base.trim_end_matches('/');
        let full_slug = format!("{owner}/{repo}");

        current_step = 2;
        emit(
            &mut on_progress,
            "creating_repo",
            current_step,
            Some(full_slug.clone()),
        );
        let repo_url_api = format!("{api_root}/repos/{full_slug}");
        let (view_status, view_bytes) =
            github_json_request(&client, reqwest::Method::GET, &repo_url_api, &token, None).await?;
        let created_repo = match view_status {
            200 => false,
            404 => {
                if !request.create_repo {
                    return Err(FusionError::new(
                        ErrorCode::Io,
                        format!("GitHub repository '{full_slug}' does not exist."),
                    ));
                }
                let mut payload = json!({
                    "name": repo,
                    "private": false,
                    "auto_init": true
                });
                if let Some(desc) = request
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    payload["description"] = json!(desc);
                }
                let create_url = format!("{api_root}/user/repos");
                let (create_status, create_bytes) = github_json_request(
                    &client,
                    reqwest::Method::POST,
                    &create_url,
                    &token,
                    Some(&payload),
                )
                .await?;
                if create_status != 201 && create_status != 200 {
                    return Err(FusionError::new(
                        ErrorCode::Io,
                        github_api_error_message(&create_bytes, create_status),
                    ));
                }
                true
            }
            other => {
                return Err(FusionError::new(
                    ErrorCode::Network,
                    github_api_error_message(&view_bytes, other),
                ));
            }
        };

        if !created_repo {
            let pages_url_api = format!("{repo_url_api}/pages");
            let (status, bytes) =
                github_json_request(&client, reqwest::Method::GET, &pages_url_api, &token, None)
                    .await?;
            match status {
                200 => {
                    return Err(FusionError::new(
                        ErrorCode::Network,
                        format!("GitHub Pages already exists in '{full_slug}'. Studio does not change existing Pages settings."),
                    ));
                }
                404 => {}
                other => {
                    return Err(FusionError::new(
                        ErrorCode::Network,
                        github_api_error_message(&bytes, other),
                    ));
                }
            }
            let branch_ref_url = format!("{repo_url_api}/git/ref/heads/gh-pages");
            let (status, bytes) =
                github_json_request(&client, reqwest::Method::GET, &branch_ref_url, &token, None)
                    .await?;
            match status {
                200 => {
                    return Err(FusionError::new(
                        ErrorCode::Network,
                        format!("'gh-pages' already exists in '{full_slug}'. Studio cannot update an existing deployment branch; choose another repository."),
                    ));
                }
                404 => {}
                other => {
                    return Err(FusionError::new(
                        ErrorCode::Network,
                        github_api_error_message(&bytes, other),
                    ));
                }
            }
        }

        current_step = 3;
        emit(
            &mut on_progress,
            "pushing",
            current_step,
            Some("gh-pages".to_owned()),
        );
        let blobs_url = format!("{api_root}/repos/{full_slug}/git/blobs");
        let mut tree_entries = Vec::with_capacity(files.len());
        for (rel_path, bytes) in files {
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let blob_payload = json!({
                "content": encoded,
                "encoding": "base64"
            });
            let mut attempt = 0u8;
            let blob_sha = loop {
                attempt += 1;
                let (blob_status, blob_bytes) = github_json_request(
                    &client,
                    reqwest::Method::POST,
                    &blobs_url,
                    &token,
                    Some(&blob_payload),
                )
                .await?;
                if blob_status == 201 || blob_status == 200 {
                    break parse_sha_field(&blob_bytes, "blob")?;
                }
                if blob_status == 409 && attempt < 4 {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                return Err(FusionError::new(
                    ErrorCode::Network,
                    github_api_error_message(&blob_bytes, blob_status),
                ));
            };
            tree_entries.push(json!({
                "path": rel_path,
                "mode": "100644",
                "type": "blob",
                "sha": blob_sha
            }));
        }

        let trees_url = format!("{api_root}/repos/{full_slug}/git/trees");
        let (tree_status, tree_bytes) = github_json_request(
            &client,
            reqwest::Method::POST,
            &trees_url,
            &token,
            Some(&json!({ "tree": tree_entries })),
        )
        .await?;
        if tree_status != 201 && tree_status != 200 {
            return Err(FusionError::new(
                ErrorCode::Network,
                github_api_error_message(&tree_bytes, tree_status),
            ));
        }
        let tree_sha = parse_sha_field(&tree_bytes, "tree")?;

        let commits_url = format!("{api_root}/repos/{full_slug}/git/commits");
        let (commit_status, commit_bytes) = github_json_request(
            &client,
            reqwest::Method::POST,
            &commits_url,
            &token,
            Some(&json!({
                "message": "Publish Fusion Source v1.0",
                "tree": tree_sha,
                "parents": []
            })),
        )
        .await?;
        if commit_status != 201 && commit_status != 200 {
            return Err(FusionError::new(
                ErrorCode::Network,
                github_api_error_message(&commit_bytes, commit_status),
            ));
        }
        let commit_sha = parse_sha_field(&commit_bytes, "commit")?;

        let create_ref_url = format!("{api_root}/repos/{full_slug}/git/refs");
        let (ref_status, ref_bytes) = github_json_request(
            &client,
            reqwest::Method::POST,
            &create_ref_url,
            &token,
            Some(&json!({
                "ref": "refs/heads/gh-pages",
                "sha": commit_sha
            })),
        )
        .await?;
        // The branch can appear after preflight. Never fall back to updating it.
        if ref_status == 422 {
            let detail = github_api_error_message(&ref_bytes, ref_status);
            return Err(FusionError::new(
                ErrorCode::Network,
                format!("Cannot create 'gh-pages' in '{full_slug}': {detail} Studio does not update existing deployment branches."),
            ));
        }
        if ref_status != 201 && ref_status != 200 {
            return Err(FusionError::new(
                ErrorCode::Network,
                github_api_error_message(&ref_bytes, ref_status),
            ));
        }

        current_step = 4;
        emit(
            &mut on_progress,
            "enabling_pages",
            current_step,
            Some(full_slug.clone()),
        );
        let pages_url_api = format!("{api_root}/repos/{full_slug}/pages");
        let pages_payload = json!({
            "source": {
                "branch": "gh-pages",
                "path": "/"
            }
        });
        let (pages_status, pages_bytes) = github_json_request(
            &client,
            reqwest::Method::POST,
            &pages_url_api,
            &token,
            Some(&pages_payload),
        )
        .await?;
        if pages_status != 201 && pages_status != 200 {
            return Err(FusionError::new(
                ErrorCode::Network,
                github_api_error_message(&pages_bytes, pages_status),
            ));
        }

        let repo_url = format!("https://github.com/{full_slug}");
        let pages_url = format!("https://{}.github.io/{repo}/", owner.to_ascii_lowercase());
        let source_index_url = format!("{pages_url}source-index.json");
        let encoded_index: String =
            url::form_urlencoded::byte_serialize(source_index_url.as_bytes()).collect();
        let deep_link_url = format!("fusion://source/add?url={encoded_index}");

        Ok(StudioDeployGithubPagesReport {
            repo_url,
            pages_url,
            source_index_url,
            deep_link_url,
            branch: "gh-pages".to_owned(),
            created_repo,
        })
    }
    .await;

    match &outcome {
        Ok(_) => emit(&mut on_progress, "completed", TOTAL_STEPS, None),
        Err(err) => emit(
            &mut on_progress,
            "failed",
            current_step,
            Some(err.message.clone()),
        ),
    }
    outcome
}

pub async fn deploy_site_via_github_api<F>(
    _request: StudioDeployGithubPagesRequest,
    _data_dir: &Path,
    mut on_progress: F,
) -> Result<StudioDeployGithubPagesReport, FusionError>
where
    F: FnMut(StudioProgressEvent),
{
    let event = |stage: &str, detail: Option<String>| StudioProgressEvent {
        operation: "deploy_github_pages".to_owned(),
        stage: stage.to_owned(),
        step_index: 1,
        total_steps: 1,
        detail,
    };
    on_progress(event("preparing", None));
    let error = FusionError::new(
        ErrorCode::InvalidSourceSignature,
        "Automatic deployment requires verified signed staging. Build site/ and upload it manually.",
    );
    on_progress(event("failed", Some(error.message.clone())));
    Err(error)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::{Arc, Mutex};

    use http_body_util::{BodyExt, Full};
    use hyper::body::{Bytes, Incoming};
    use hyper::service::service_fn;
    use hyper::{Method, Request, Response, StatusCode};
    use hyper_util::rt::TokioIo;
    use tokio::net::TcpListener;

    use super::*;

    type RouteLog = Arc<Mutex<Vec<(String, String, String)>>>;

    async fn spawn_mock_github_server<F>(
        handler: F,
    ) -> (String, RouteLog, tokio::task::JoinHandle<()>)
    where
        F: Fn(&str, &str, &str, usize) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let log: RouteLog = Arc::new(Mutex::new(Vec::new()));
        let log_clone = Arc::clone(&log);
        let handler = Arc::new(handler);

        let handle = tokio::spawn(async move {
            let mut count = 0usize;
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    break;
                };
                let log_req = Arc::clone(&log_clone);
                let handler_req = Arc::clone(&handler);
                tokio::spawn(async move {
                    let service = service_fn(move |req: Request<Incoming>| {
                        let log_inner = Arc::clone(&log_req);
                        let handler_inner = Arc::clone(&handler_req);
                        async move {
                            let method = req.method().as_str().to_owned();
                            let path = req.uri().path().to_owned();
                            let body_bytes = req
                                .into_body()
                                .collect()
                                .await
                                .map(|b| b.to_bytes())
                                .unwrap_or_default();
                            let body_str = String::from_utf8_lossy(&body_bytes).into_owned();
                            let idx = {
                                let mut guard = log_inner.lock().unwrap();
                                guard.push((method.clone(), path.clone(), body_str.clone()));
                                guard.len()
                            };
                            let (status, resp_body) = handler_inner(&method, &path, &body_str, idx);
                            let response = Response::builder()
                                .status(StatusCode::from_u16(status).unwrap())
                                .header("Content-Type", "application/json")
                                .body(Full::new(Bytes::from(resp_body)))
                                .unwrap();
                            Ok::<_, Infallible>(response)
                        }
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(socket), service)
                        .await;
                });
                count += 1;
                if count > 200 {
                    break;
                }
            }
        });
        (format!("http://127.0.0.1:{port}"), log, handle)
    }

    #[test]
    fn dpapi_round_trip_protects_and_restores_token() {
        assert!(validate_client_id(DEFAULT_GITHUB_OAUTH_CLIENT_ID).is_ok());
        let temp = tempfile::tempdir().unwrap();
        let secret = "gho_superSecretTestToken123456";
        save_oauth_token(temp.path(), secret).unwrap();

        let disk_bytes = fs::read(token_path(temp.path())).unwrap();
        #[cfg(windows)]
        assert!(
            !disk_bytes
                .windows(secret.len())
                .any(|w| w == secret.as_bytes()),
            "DPAPI encrypted credential must not contain plaintext token bytes"
        );

        let restored = load_oauth_token(temp.path()).unwrap();
        assert_eq!(restored.as_deref(), Some(secret));

        clear_oauth_token(temp.path()).unwrap();
        assert_eq!(load_oauth_token(temp.path()).unwrap(), None);
    }

    #[tokio::test]
    async fn device_flow_start_poll_and_logout_round_trip() {
        let temp = tempfile::tempdir().unwrap();
        let poll_attempts = Arc::new(Mutex::new(0usize));
        let poll_counter = Arc::clone(&poll_attempts);

        let (base_url, _log, server) =
            spawn_mock_github_server(move |_method, path, _body, _| {
                if path == "/login/device/code" {
                    return (
                        200,
                        json!({
                            "device_code": "dev-code-xyz",
                            "user_code": "ABCD-1234",
                            "verification_uri": "https://github.com/login/device",
                            "expires_in": 900,
                            "interval": 5
                        })
                        .to_string(),
                    );
                }
                if path == "/login/oauth/access_token" {
                    let mut count = poll_counter.lock().unwrap();
                    *count += 1;
                    return match *count {
                    1 => (200, json!({ "error": "authorization_pending" }).to_string()),
                    2 => (200, json!({ "error": "slow_down", "interval": 10 }).to_string()),
                    _ => (
                        200,
                        json!({ "access_token": "gho_test_access_999", "token_type": "bearer" })
                            .to_string(),
                    ),
                };
                }
                if path == "/user" {
                    return (200, json!({ "login": "mockuser" }).to_string());
                }
                (404, json!({ "message": "not found" }).to_string())
            })
            .await;

        let started = github_device_start_at(&base_url, "Iv1.1234567890", false)
            .await
            .unwrap();
        assert_eq!(started.user_code, "ABCD-1234");
        assert_eq!(started.device_code, "dev-code-xyz");

        let p1 = github_device_poll_at(
            &base_url,
            &base_url,
            temp.path(),
            "Iv1.1234567890",
            &started.device_code,
        )
        .await
        .unwrap();
        assert_eq!(p1.status, "pending");

        let p2 = github_device_poll_at(
            &base_url,
            &base_url,
            temp.path(),
            "Iv1.1234567890",
            &started.device_code,
        )
        .await
        .unwrap();
        assert_eq!(p2.status, "slow_down");
        assert_eq!(p2.interval, Some(10));

        let p3 = github_device_poll_at(
            &base_url,
            &base_url,
            temp.path(),
            "Iv1.1234567890",
            &started.device_code,
        )
        .await
        .unwrap();
        assert_eq!(p3.status, "authorized");
        assert_eq!(p3.login.as_deref(), Some("mockuser"));

        let resolved = resolve_github_auth_at(&base_url, temp.path(), false).await;
        assert_eq!(resolved.auth_source, GithubAuthSource::Oauth);
        assert_eq!(resolved.login.as_deref(), Some("mockuser"));

        clear_oauth_token(temp.path()).unwrap();
        let after_logout = resolve_github_auth_at(&base_url, temp.path(), false).await;
        assert_eq!(after_logout.auth_source, GithubAuthSource::None);

        server.abort();
        let _ = Method::GET;
    }

    async fn assert_existing_repo_deploy_refused(
        pages_status: u16,
        preflight_status: u16,
        create_pages_status: Option<u16>,
        expected_requests: &[(&str, &str)],
    ) -> FusionError {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("data");
        let site_dir = temp.path().join("site");
        fs::create_dir_all(&site_dir).unwrap();
        fs::write(site_dir.join("index.html"), b"<html>demo</html>").unwrap();
        fs::write(site_dir.join("source-index.json"), b"{}").unwrap();
        save_oauth_token(&data_dir, "local-mock-token").unwrap();

        let (base_url, log, server) = spawn_mock_github_server(move |method, path, _, _| {
            let (status, body) = match (method, path) {
                ("GET", "/user") => (200, json!({ "login": "mockuser" })),
                ("GET", "/repos/mockuser/fusion-test") => (200, json!({})),
                ("GET", "/repos/mockuser/fusion-test/pages") => (
                    pages_status,
                    json!({ "build_type": "workflow", "source": null }),
                ),
                ("GET", "/repos/mockuser/fusion-test/git/ref/heads/gh-pages") => {
                    (preflight_status, json!({}))
                }
                ("POST", "/repos/mockuser/fusion-test/git/blobs") => {
                    (201, json!({ "sha": "blob" }))
                }
                ("POST", "/repos/mockuser/fusion-test/git/trees") => {
                    (201, json!({ "sha": "tree" }))
                }
                ("POST", "/repos/mockuser/fusion-test/git/commits") => {
                    (201, json!({ "sha": "commit" }))
                }
                ("POST", "/repos/mockuser/fusion-test/git/refs") => {
                    if create_pages_status.is_some() {
                        (201, json!({}))
                    } else {
                        (422, json!({ "message": "Reference already exists" }))
                    }
                }
                ("PATCH", "/repos/mockuser/fusion-test/git/refs/heads/gh-pages") => {
                    (200, json!({}))
                }
                ("POST", "/repos/mockuser/fusion-test/pages") => (
                    create_pages_status.unwrap_or(201),
                    json!({ "message": "Pages already exists" }),
                ),
                ("PUT", "/repos/mockuser/fusion-test/pages") => (204, json!({})),
                _ => (500, json!({ "message": "Unexpected mock route" })),
            };
            (status, body.to_string())
        })
        .await;

        let outcome = deploy_site_via_github_api_at(
            StudioDeployGithubPagesRequest {
                site_dir: site_dir.to_string_lossy().into_owned(),
                owner: "mockuser".into(),
                repo: "fusion-test".into(),
                description: None,
                create_repo: false,
            },
            &base_url,
            &data_dir,
            false,
            |_| {},
        )
        .await;
        server.abort();

        let calls = log.lock().unwrap();
        let requests: Vec<_> = calls
            .iter()
            .map(|(method, path, _)| (method.as_str(), path.as_str()))
            .collect();
        assert_eq!(requests.as_slice(), expected_requests);
        outcome.unwrap_err()
    }

    #[tokio::test]
    async fn deploy_site_via_github_api_refuses_existing_pages_before_upload() {
        let err = assert_existing_repo_deploy_refused(
            200,
            404,
            None,
            &[
                ("GET", "/user"),
                ("GET", "/repos/mockuser/fusion-test"),
                ("GET", "/repos/mockuser/fusion-test/pages"),
            ],
        )
        .await;
        assert!(err.message.contains("Pages already exists"), "{err}");
    }

    #[tokio::test]
    async fn deploy_site_via_github_api_refuses_existing_branch_before_upload() {
        let err = assert_existing_repo_deploy_refused(
            404,
            200,
            None,
            &[
                ("GET", "/user"),
                ("GET", "/repos/mockuser/fusion-test"),
                ("GET", "/repos/mockuser/fusion-test/pages"),
                ("GET", "/repos/mockuser/fusion-test/git/ref/heads/gh-pages"),
            ],
        )
        .await;
        assert!(err.message.contains("'gh-pages' already exists"), "{err}");
    }

    #[tokio::test]
    async fn deploy_site_via_github_api_never_updates_ref_after_create_conflict() {
        let err = assert_existing_repo_deploy_refused(
            404,
            404,
            None,
            &[
                ("GET", "/user"),
                ("GET", "/repos/mockuser/fusion-test"),
                ("GET", "/repos/mockuser/fusion-test/pages"),
                ("GET", "/repos/mockuser/fusion-test/git/ref/heads/gh-pages"),
                ("POST", "/repos/mockuser/fusion-test/git/blobs"),
                ("POST", "/repos/mockuser/fusion-test/git/blobs"),
                ("POST", "/repos/mockuser/fusion-test/git/blobs"),
                ("POST", "/repos/mockuser/fusion-test/git/trees"),
                ("POST", "/repos/mockuser/fusion-test/git/commits"),
                ("POST", "/repos/mockuser/fusion-test/git/refs"),
            ],
        )
        .await;
        assert!(err.message.contains("HTTP 422"), "{err}");
        assert!(err.message.contains("'gh-pages'"), "{err}");
    }

    #[tokio::test]
    async fn deploy_site_via_github_api_never_updates_pages_after_create_conflict() {
        let err = assert_existing_repo_deploy_refused(
            404,
            404,
            Some(409),
            &[
                ("GET", "/user"),
                ("GET", "/repos/mockuser/fusion-test"),
                ("GET", "/repos/mockuser/fusion-test/pages"),
                ("GET", "/repos/mockuser/fusion-test/git/ref/heads/gh-pages"),
                ("POST", "/repos/mockuser/fusion-test/git/blobs"),
                ("POST", "/repos/mockuser/fusion-test/git/blobs"),
                ("POST", "/repos/mockuser/fusion-test/git/blobs"),
                ("POST", "/repos/mockuser/fusion-test/git/trees"),
                ("POST", "/repos/mockuser/fusion-test/git/commits"),
                ("POST", "/repos/mockuser/fusion-test/git/refs"),
                ("POST", "/repos/mockuser/fusion-test/pages"),
            ],
        )
        .await;
        assert!(err.message.contains("HTTP 409"), "{err}");
    }

    #[tokio::test]
    async fn deploy_site_via_github_api_rejects_path_only_before_network() {
        let data_dir = tempfile::tempdir().unwrap();
        let bypass = StudioDeployGithubPagesRequest {
            site_dir: String::new(),
            owner: "mockuser".into(),
            repo: "fusion-test".into(),
            description: None,
            create_repo: true,
        };
        let mut stages = Vec::new();
        let err = deploy_site_via_github_api(bypass, data_dir.path(), |event| {
            stages.push(event.stage);
        })
        .await
        .unwrap_err();
        // Empty path is intentional: the staging gate must run before even looking at site/.
        assert_eq!(err.code, ErrorCode::InvalidSourceSignature);
        assert!(err.message.contains("signed staging"), "{err}");
        assert_eq!(stages, ["preparing", "failed"]);
    }

    #[tokio::test]
    async fn deploy_site_via_github_api_creates_repo_uploads_blobs_and_enables_pages() {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("data");
        let site_dir = temp.path().join("site");
        fs::create_dir_all(&data_dir).unwrap();
        fs::create_dir_all(site_dir.join("manifests")).unwrap();
        fs::write(site_dir.join("index.html"), b"<html>demo</html>").unwrap();
        fs::write(
            site_dir.join("source-index.json"),
            b"{\"source_info\":{\"id\":\"gta4-source\"}}",
        )
        .unwrap();
        fs::write(site_dir.join("manifests/gta4.json"), b"{}").unwrap();
        save_oauth_token(&data_dir, "gho_deploy_token").unwrap();

        let (base_url, log, server) =
            spawn_mock_github_server(move |method, path, _body, idx| match (method, path) {
                ("GET", "/user") => (200, json!({ "login": "blessdevhq" }).to_string()),
                ("GET", "/repos/blessdevhq/fusion-gta4-source") => {
                    (404, json!({ "message": "Not Found" }).to_string())
                }
                ("POST", "/user/repos") => {
                    (201, json!({ "name": "fusion-gta4-source" }).to_string())
                }
                ("POST", "/repos/blessdevhq/fusion-gta4-source/git/blobs") => {
                    (201, json!({ "sha": format!("blob-sha-{idx}") }).to_string())
                }
                ("POST", "/repos/blessdevhq/fusion-gta4-source/git/trees") => {
                    (201, json!({ "sha": "tree-sha-1" }).to_string())
                }
                ("POST", "/repos/blessdevhq/fusion-gta4-source/git/commits") => {
                    (201, json!({ "sha": "commit-sha-1" }).to_string())
                }
                ("POST", "/repos/blessdevhq/fusion-gta4-source/git/refs") => {
                    (201, json!({ "ref": "refs/heads/gh-pages" }).to_string())
                }
                ("POST", "/repos/blessdevhq/fusion-gta4-source/pages") => (
                    201,
                    json!({ "html_url": "https://blessdevhq.github.io/fusion-gta4-source/" })
                        .to_string(),
                ),
                _ => (
                    404,
                    json!({ "message": format!("unhandled {method} {path}") }).to_string(),
                ),
            })
            .await;

        let mut stages = Vec::new();
        let report = deploy_site_via_github_api_at(
            StudioDeployGithubPagesRequest {
                site_dir: site_dir.to_string_lossy().into_owned(),
                owner: "blessdevhq".into(),
                repo: "fusion-gta4-source".into(),
                description: Some("GTA IV Fusion Source".into()),
                create_repo: true,
            },
            &base_url,
            &data_dir,
            false,
            |ev| stages.push(ev.stage),
        )
        .await
        .unwrap();

        assert!(report.created_repo);
        assert_eq!(
            report.repo_url,
            "https://github.com/blessdevhq/fusion-gta4-source"
        );
        assert_eq!(
            report.pages_url,
            "https://blessdevhq.github.io/fusion-gta4-source/"
        );
        assert_eq!(
            report.source_index_url,
            "https://blessdevhq.github.io/fusion-gta4-source/source-index.json"
        );
        assert_eq!(
            stages,
            vec![
                "preparing",
                "creating_repo",
                "pushing",
                "enabling_pages",
                "completed"
            ]
        );

        let calls_before = {
            let recorded = log.lock().unwrap();
            assert!(recorded.iter().any(|(m, p, b)| m == "POST"
                && p == "/user/repos"
                && b.contains("\"auto_init\":true")));
            let blob_count = recorded
                .iter()
                .filter(|(m, p, _)| m == "POST" && p.ends_with("/git/blobs"))
                .count();
            assert_eq!(blob_count, 4); // .nojekyll + index.html + manifests/gta4.json + source-index.json
            recorded.len()
        };

        // Confirm .pem inside site/ is still rejected before any HTTP traffic.
        fs::write(site_dir.join("leak.pem"), b"PRIVATE KEY").unwrap();
        let err = deploy_site_via_github_api_at(
            StudioDeployGithubPagesRequest {
                site_dir: site_dir.to_string_lossy().into_owned(),
                owner: "blessdevhq".into(),
                repo: "fusion-gta4-source".into(),
                description: None,
                create_repo: true,
            },
            &base_url,
            &data_dir,
            false,
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidPath);
        assert_eq!(log.lock().unwrap().len(), calls_before);

        server.abort();
    }
}
