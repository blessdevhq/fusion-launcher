//! Public Steam Store search & appdetails metadata fetcher with in-memory TTL caching.
//! Zero API key required; only official public HTTPS Steam Store / CDN endpoints are used.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fusion_source::adapters::https_url;
use crate::fusion_source::errors::{ErrorCode, FusionError};

const MAX_SEARCH_BYTES: usize = 1024 * 1024;
const MAX_APPDETAILS_BYTES: usize = 2 * 1024 * 1024;
const SEARCH_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const DETAILS_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const API_TIMEOUT: Duration = Duration::from_secs(10);
const CDN_PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamSearchHit {
    pub app_id: String,
    pub name: String,
    pub tiny_image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamScreenshot {
    pub id: u64,
    pub thumbnail_url: String,
    pub full_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamTrailer {
    pub id: u64,
    pub name: String,
    pub thumbnail_url: String,
    pub direct_video_url: Option<String>,
    pub hls_url: Option<String>,
    pub highlight: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAchievementHighlight {
    pub name: String,
    pub icon_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAppMetadata {
    pub app_id: String,
    pub name: String,
    pub short_description: String,
    pub header_image: Option<String>,
    pub cover_url: String,
    pub hero_url: Option<String>,
    pub logo_url: Option<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub release_date: Option<String>,
    pub genres: Vec<String>,
    pub screenshots: Vec<SteamScreenshot>,
    pub trailers: Vec<SteamTrailer>,
    pub achievements_total: u32,
    pub achievements_highlighted: Vec<SteamAchievementHighlight>,
    pub steam_store_url: String,
}

struct CachedValue<T> {
    expires_at: Instant,
    value: T,
}

static SEARCH_CACHE: OnceLock<Mutex<HashMap<String, CachedValue<Vec<SteamSearchHit>>>>> =
    OnceLock::new();
static DETAILS_CACHE: OnceLock<Mutex<HashMap<String, CachedValue<SteamAppMetadata>>>> =
    OnceLock::new();

fn search_cache() -> &'static Mutex<HashMap<String, CachedValue<Vec<SteamSearchHit>>>> {
    SEARCH_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn details_cache() -> &'static Mutex<HashMap<String, CachedValue<SteamAppMetadata>>> {
    DETAILS_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn steam_language(locale: Option<&str>) -> &'static str {
    match locale
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some(lang) if lang.starts_with("ru") => "russian",
        _ => "english",
    }
}

pub fn validate_steam_app_id(raw: &str) -> Result<String, FusionError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 12 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Steam AppID must contain 1 to 12 ASCII digits (for example: 12210).",
        ));
    }
    Ok(trimmed.to_owned())
}

pub fn clean_game_search_query(raw: &str) -> String {
    let mut normalized = String::with_capacity(raw.len());
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth > 0 || bracket_depth > 0 => {}
            '.' | '_' => normalized.push(' '),
            other => normalized.push(other),
        }
    }

    let mut tokens: Vec<&str> = Vec::new();
    for raw_token in normalized.split_whitespace() {
        let lower = raw_token.to_ascii_lowercase();
        if matches!(lower.as_str(), "v" | "ver" | "version" | "build") {
            break;
        }
        if lower.starts_with('v')
            && lower.len() > 1
            && lower[1..].bytes().all(|b| b.is_ascii_digit())
        {
            break;
        }
        if raw_token.bytes().all(|b| b.is_ascii_digit())
            && tokens
                .last()
                .is_some_and(|prev| prev.eq_ignore_ascii_case("v"))
        {
            tokens.pop();
            break;
        }
        tokens.push(raw_token);
    }

    let mut joined = tokens.join(" ");
    for suffix in [
        "Definitive Edition",
        "Complete Edition",
        "Game of the Year Edition",
        "GOTY Edition",
        "Special Edition",
        "Enhanced Edition",
        "Anniversary Edition",
        "Remastered",
        "Modpack",
        "Pack",
    ] {
        let lower_joined = joined.to_ascii_lowercase();
        let lower_suffix = suffix.to_ascii_lowercase();
        if lower_joined.ends_with(&lower_suffix) && joined.len() > suffix.len() {
            let cut = joined.len() - suffix.len();
            let candidate = joined[..cut].trim_end_matches([' ', ':', '-', '–', '—']);
            if !candidate.is_empty() {
                joined = candidate.to_owned();
                break;
            }
        }
    }

    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sanitize_https_media_url(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upgraded = if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        trimmed.to_owned()
    };
    https_url(&upgraded).ok().map(|url| url.into())
}

fn decode_basic_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_owned()
}

pub fn parse_storesearch_json(bytes: &[u8]) -> Result<Vec<SteamSearchHit>, FusionError> {
    let root: Value = serde_json::from_slice(bytes).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Invalid Steam storesearch JSON: {error}"),
        )
    })?;
    let Some(items) = root.get("items").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut hits = Vec::new();
    for item in items.iter().take(8) {
        let Some(id_num) = item.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let Some(name) = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let tiny_image = sanitize_https_media_url(item.get("tiny_image").and_then(Value::as_str));
        hits.push(SteamSearchHit {
            app_id: id_num.to_string(),
            name: decode_basic_html_entities(name),
            tiny_image,
        });
    }
    Ok(hits)
}

fn extract_movie_direct_url(movie: &Value) -> Option<String> {
    for container in ["mp4", "webm"] {
        if let Some(obj) = movie.get(container).and_then(Value::as_object) {
            for key in ["max", "480"] {
                if let Some(url) = sanitize_https_media_url(obj.get(key).and_then(Value::as_str)) {
                    return Some(url);
                }
            }
        }
    }
    None
}

pub fn parse_appdetails_json(
    app_id: &str,
    bytes: &[u8],
    portrait_cover: Option<String>,
    hero: Option<String>,
    logo: Option<String>,
) -> Result<SteamAppMetadata, FusionError> {
    let app_id = validate_steam_app_id(app_id)?;
    let root: Value = serde_json::from_slice(bytes).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Invalid Steam appdetails JSON: {error}"),
        )
    })?;
    let entry = root.get(&app_id).ok_or_else(|| {
        FusionError::new(
            ErrorCode::Network,
            format!("Steam appdetails missing entry for AppID {app_id}."),
        )
    })?;
    if entry.get("success").and_then(Value::as_bool) != Some(true) {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            format!("Steam Store has no public details for AppID {app_id}."),
        ));
    }
    let data = entry.get("data").ok_or_else(|| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Steam appdetails missing data object for AppID {app_id}."),
        )
    })?;

    let name = data
        .get("name")
        .and_then(Value::as_str)
        .map(decode_basic_html_entities)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| format!("Steam App {app_id}"));
    let short_description = data
        .get("short_description")
        .and_then(Value::as_str)
        .map(decode_basic_html_entities)
        .unwrap_or_default();

    let header_image = sanitize_https_media_url(data.get("header_image").and_then(Value::as_str));
    let background_raw =
        sanitize_https_media_url(data.get("background_raw").and_then(Value::as_str));
    let background = sanitize_https_media_url(data.get("background").and_then(Value::as_str));

    let developers = data
        .get("developers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(decode_basic_html_entities)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let publishers = data
        .get("publishers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(decode_basic_html_entities)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let release_date = data
        .pointer("/release_date/date")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let genres = data
        .get("genres")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("description").and_then(Value::as_str))
                .map(decode_basic_html_entities)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let screenshots = data
        .get("screenshots")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(16)
                .filter_map(|item| {
                    let id = item.get("id").and_then(Value::as_u64)?;
                    let thumbnail_url = sanitize_https_media_url(
                        item.get("path_thumbnail").and_then(Value::as_str),
                    )?;
                    let full_url =
                        sanitize_https_media_url(item.get("path_full").and_then(Value::as_str))
                            .unwrap_or_else(|| thumbnail_url.clone());
                    Some(SteamScreenshot {
                        id,
                        thumbnail_url,
                        full_url,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let trailers = data
        .get("movies")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(8)
                .filter_map(|item| {
                    let id = item.get("id").and_then(Value::as_u64)?;
                    let movie_name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .map(decode_basic_html_entities)
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| "Trailer".to_owned());
                    let thumbnail_url =
                        sanitize_https_media_url(item.get("thumbnail").and_then(Value::as_str))?;
                    let direct_video_url = extract_movie_direct_url(item);
                    let hls_url =
                        sanitize_https_media_url(item.get("hls_h264").and_then(Value::as_str));
                    let highlight = item
                        .get("highlight")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    Some(SteamTrailer {
                        id,
                        name: movie_name,
                        thumbnail_url,
                        direct_video_url,
                        hls_url,
                        highlight,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let achievements_total = data
        .pointer("/achievements/total")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let achievements_highlighted = data
        .pointer("/achievements/highlighted")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(12)
                .filter_map(|item| {
                    let ach_name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .map(decode_basic_html_entities)
                        .filter(|v| !v.is_empty())?;
                    let icon_url =
                        sanitize_https_media_url(item.get("path").and_then(Value::as_str))?;
                    Some(SteamAchievementHighlight {
                        name: ach_name,
                        icon_url,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let cover_url = portrait_cover
        .and_then(|u| sanitize_https_media_url(Some(&u)))
        .or_else(|| header_image.clone())
        .unwrap_or_else(|| {
            format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg")
        });
    let hero_url = hero
        .and_then(|u| sanitize_https_media_url(Some(&u)))
        .or(background_raw)
        .or(background)
        .or_else(|| header_image.clone());
    let logo_url = logo.and_then(|u| sanitize_https_media_url(Some(&u)));

    Ok(SteamAppMetadata {
        steam_store_url: format!("https://store.steampowered.com/app/{app_id}/"),
        app_id,
        name,
        short_description,
        header_image,
        cover_url,
        hero_url,
        logo_url,
        developers,
        publishers,
        release_date,
        genres,
        screenshots,
        trailers,
        achievements_total,
        achievements_highlighted,
    })
}

async fn read_bounded_bytes(
    url: &str,
    timeout: Duration,
    limit: usize,
) -> Result<Vec<u8>, FusionError> {
    let parsed = https_url(url)?;
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))?;
    let mut response = client
        .get(parsed)
        .send()
        .await
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))?;
    if !response.status().is_success() {
        return Err(FusionError::new(
            ErrorCode::Network,
            format!("Steam API returned HTTP {}", response.status()),
        ));
    }
    if let Some(len) = response.content_length() {
        if len > limit as u64 {
            return Err(FusionError::new(
                ErrorCode::TransferLimitExceeded,
                "Steam API response exceeds size limit.",
            ));
        }
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| FusionError::new(ErrorCode::Network, error.to_string()))?
    {
        if bytes.len() + chunk.len() > limit {
            return Err(FusionError::new(
                ErrorCode::TransferLimitExceeded,
                "Steam API response exceeds size limit.",
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn probe_steam_cdn_url(client: &reqwest::Client, url: String) -> Option<String> {
    let parsed = https_url(&url).ok()?;
    let resp = client.head(parsed).send().await.ok()?;
    if resp.status().is_success() {
        Some(url)
    } else {
        None
    }
}

async fn probe_steam_cdn_artwork(app_id: &str) -> (Option<String>, Option<String>, Option<String>) {
    let Ok(client) = reqwest::Client::builder()
        .timeout(CDN_PROBE_TIMEOUT)
        .build()
    else {
        return (None, None, None);
    };
    let base =
        format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app_id}");
    let (portrait_2x, portrait_1x, hero, logo) = tokio::join!(
        probe_steam_cdn_url(&client, format!("{base}/library_600x900_2x.jpg")),
        probe_steam_cdn_url(&client, format!("{base}/library_600x900.jpg")),
        probe_steam_cdn_url(&client, format!("{base}/library_hero.jpg")),
        probe_steam_cdn_url(&client, format!("{base}/logo.png")),
    );
    (portrait_2x.or(portrait_1x), hero, logo)
}

pub async fn steam_search_apps(
    query: &str,
    locale: Option<&str>,
) -> Result<Vec<SteamSearchHit>, FusionError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let lang = steam_language(locale);
    let cache_key = format!("{lang}:{}", trimmed.to_ascii_lowercase());
    if let Ok(guard) = search_cache().lock() {
        if let Some(entry) = guard.get(&cache_key) {
            if Instant::now() < entry.expires_at {
                return Ok(entry.value.clone());
            }
        }
    }

    let endpoint = url::Url::parse_with_params(
        "https://store.steampowered.com/api/storesearch/",
        &[("term", trimmed), ("l", lang), ("cc", "US")],
    )
    .map_err(|error| FusionError::new(ErrorCode::InvalidUri, error.to_string()))?;

    let bytes = read_bounded_bytes(endpoint.as_str(), API_TIMEOUT, MAX_SEARCH_BYTES).await?;
    let hits = parse_storesearch_json(&bytes)?;
    if let Ok(mut guard) = search_cache().lock() {
        guard.insert(
            cache_key,
            CachedValue {
                expires_at: Instant::now() + SEARCH_CACHE_TTL,
                value: hits.clone(),
            },
        );
    }
    Ok(hits)
}

pub async fn steam_fetch_app_metadata(
    app_id: &str,
    locale: Option<&str>,
) -> Result<SteamAppMetadata, FusionError> {
    let app_id = validate_steam_app_id(app_id)?;
    let lang = steam_language(locale);
    let cache_key = format!("{lang}:{app_id}");
    if let Ok(guard) = details_cache().lock() {
        if let Some(entry) = guard.get(&cache_key) {
            if Instant::now() < entry.expires_at {
                return Ok(entry.value.clone());
            }
        }
    }

    let endpoint = url::Url::parse_with_params(
        "https://store.steampowered.com/api/appdetails",
        &[("appids", app_id.as_str()), ("l", lang), ("cc", "US")],
    )
    .map_err(|error| FusionError::new(ErrorCode::InvalidUri, error.to_string()))?;

    let (bytes_res, (portrait, hero, logo)) = tokio::join!(
        read_bounded_bytes(endpoint.as_str(), API_TIMEOUT, MAX_APPDETAILS_BYTES),
        probe_steam_cdn_artwork(&app_id),
    );
    let bytes = bytes_res?;
    let metadata = parse_appdetails_json(&app_id, &bytes, portrait, hero, logo)?;

    if let Ok(mut guard) = details_cache().lock() {
        guard.insert(
            cache_key,
            CachedValue {
                expires_at: Instant::now() + DETAILS_CACHE_TTL,
                value: metadata.clone(),
            },
        );
    }
    Ok(metadata)
}

pub fn open_verified_https_url(raw_url: &str) -> Result<(), FusionError> {
    let parsed = https_url(raw_url)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", parsed.as_str()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| FusionError::new(ErrorCode::Io, error.to_string()))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(parsed.as_str())
            .spawn()
            .map_err(|error| FusionError::new(ErrorCode::Io, error.to_string()))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(parsed.as_str())
            .spawn()
            .map_err(|error| FusionError::new(ErrorCode::Io, error.to_string()))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn fusion_steam_search(
    query: String,
    locale: Option<String>,
) -> Result<Vec<SteamSearchHit>, FusionError> {
    steam_search_apps(&query, locale.as_deref()).await
}

#[tauri::command]
pub async fn fusion_steam_app_details(
    app_id: String,
    locale: Option<String>,
) -> Result<SteamAppMetadata, FusionError> {
    steam_fetch_app_metadata(&app_id, locale.as_deref()).await
}

#[tauri::command]
pub fn fusion_open_external_url(url: String) -> Result<(), FusionError> {
    open_verified_https_url(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_steam_app_id_accepts_digits_and_rejects_invalid_strings() {
        assert_eq!(validate_steam_app_id(" 12210 ").unwrap(), "12210");
        assert!(validate_steam_app_id("").is_err());
        assert!(validate_steam_app_id("12210abc").is_err());
        assert!(validate_steam_app_id("1234567890123").is_err());
    }

    #[test]
    fn clean_game_search_query_strips_version_year_and_edition_noise() {
        assert_eq!(
            clean_game_search_query("Grand Theft Auto IV. Complete Edition v.1.2.0.59 (2008-2010)"),
            "Grand Theft Auto IV"
        );
        assert_eq!(
            clean_game_search_query("Grand Theft Auto IV: Remastered"),
            "Grand Theft Auto IV"
        );
        assert_eq!(
            clean_game_search_query("Cyberpunk_2077_v2.12 [Repack]"),
            "Cyberpunk 2077"
        );
    }

    #[test]
    fn parse_storesearch_json_extracts_valid_hits_and_upgrades_http_thumbs() {
        let payload = br#"{
            "total": 1,
            "items": [
                {
                    "id": 12210,
                    "name": "Grand Theft Auto IV: The Complete Edition",
                    "tiny_image": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/capsule_231x87.jpg"
                },
                {
                    "id": 999,
                    "name": "",
                    "tiny_image": "https://example.org/x.jpg"
                }
            ]
        }"#;
        let hits = parse_storesearch_json(payload).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].app_id, "12210");
        assert_eq!(hits[0].name, "Grand Theft Auto IV: The Complete Edition");
        assert!(hits[0].tiny_image.is_some());
    }

    #[test]
    fn parse_appdetails_json_handles_hls_trailers_mp4_fallback_and_achievements() {
        let payload = br#"{
            "12210": {
                "success": true,
                "data": {
                    "name": "Grand Theft Auto IV: The Complete Edition",
                    "short_description": "Niko Bellic &amp; Liberty City.",
                    "header_image": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/header.jpg",
                    "background_raw": "https://store.akamai.steamstatic.com/images/storepagebackground/app/12210",
                    "developers": ["Rockstar North", "Rockstar Toronto"],
                    "publishers": ["Rockstar Games"],
                    "release_date": { "coming_soon": false, "date": "Mar 24, 2020" },
                    "genres": [{ "id": "1", "description": "Action" }],
                    "screenshots": [
                        {
                            "id": 0,
                            "path_thumbnail": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006360.600x338.jpg",
                            "path_full": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/0000006360.1920x1080.jpg"
                        }
                    ],
                    "movies": [
                        {
                            "id": 5152,
                            "name": "GTA IV Trailer",
                            "thumbnail": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5152/movie.jpg",
                            "hls_h264": "https://video.akamai.steamstatic.com/store_trailers/12210/1480/hls_264_master.m3u8",
                            "highlight": true
                        },
                        {
                            "id": 5153,
                            "name": "Legacy MP4 Trailer",
                            "thumbnail": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5153/movie.jpg",
                            "mp4": {
                                "480": "http://video.akamai.steamstatic.com/trailer_480.mp4",
                                "max": "https://video.akamai.steamstatic.com/trailer_max.mp4"
                            },
                            "highlight": false
                        }
                    ],
                    "achievements": {
                        "total": 55,
                        "highlighted": [
                            {
                                "name": "Off The Boat",
                                "path": "https://shared.akamai.steamstatic.com/community_assets/images/apps/12210/icon.jpg"
                            }
                        ]
                    }
                }
            }
        }"#;
        let meta = parse_appdetails_json(
            "12210",
            payload,
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/library_600x900_2x.jpg".into()),
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/library_hero.jpg".into()),
            None,
        )
        .unwrap();

        assert_eq!(meta.app_id, "12210");
        assert_eq!(meta.short_description, "Niko Bellic & Liberty City.");
        assert!(meta.cover_url.ends_with("library_600x900_2x.jpg"));
        assert!(meta
            .hero_url
            .as_deref()
            .unwrap()
            .ends_with("library_hero.jpg"));
        assert_eq!(meta.developers, vec!["Rockstar North", "Rockstar Toronto"]);
        assert_eq!(meta.genres, vec!["Action"]);
        assert_eq!(meta.screenshots.len(), 1);
        assert_eq!(meta.trailers.len(), 2);
        assert!(meta.trailers[0].direct_video_url.is_none());
        assert!(meta.trailers[0].hls_url.is_some());
        assert_eq!(
            meta.trailers[1].direct_video_url.as_deref(),
            Some("https://video.akamai.steamstatic.com/trailer_max.mp4")
        );
        assert_eq!(meta.achievements_total, 55);
        assert_eq!(meta.achievements_highlighted.len(), 1);
        assert_eq!(
            meta.steam_store_url,
            "https://store.steampowered.com/app/12210/"
        );
    }
}
