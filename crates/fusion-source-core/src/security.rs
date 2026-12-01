use url::Url;

/// Validate an external HTTP/HTTPS URL before issuing network requests.
pub fn validate_http_url(url: &Url, allow_dev_http: bool) -> Result<(), String> {
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Credentials in external URLs are not allowed.".to_string());
    }
    if url.host_str().is_none() {
        return Err("External URL must have a host.".to_string());
    }
    match url.scheme() {
        "https" => {
            if let Some(host) = url.host_str() {
                if crate::net::is_forbidden_target_host(host) {
                    return Err(format!(
                        "Forbidden HTTPS host: {host} (private, loopback, or SSRF target)"
                    ));
                }
            }
            Ok(())
        }
        "http" if allow_dev_http && is_loopback_host(url.host_str()) => Ok(()),
        "http" => Err("Only HTTPS URLs are allowed outside local development.".to_string()),
        scheme => Err(format!("Unsupported URL scheme: {scheme}")),
    }
}

fn is_loopback_host(host: Option<&str>) -> bool {
    matches!(
        host,
        Some("localhost") | Some("127.0.0.1") | Some("::1") | Some("[::1]")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https_and_forbidden_urls() {
        for raw in [
            "file:///repo.json",
            "data:text/plain,hello",
            "http://example.com/index.json",
            "https://user:pass@example.com/index.json",
            "https://127.0.0.1/index.json",
            "https://169.254.169.254/latest",
        ] {
            let parsed = Url::parse(raw).unwrap();
            assert!(
                validate_http_url(&parsed, false).is_err(),
                "expected error for {raw}"
            );
        }
    }

    #[test]
    fn allows_local_http_only_in_dev() {
        let local = Url::parse("http://localhost:3000/index.json").unwrap();
        assert!(validate_http_url(&local, true).is_ok());
        assert!(validate_http_url(&local, false).is_err());
        let public = Url::parse("https://example.com/index.json").unwrap();
        assert!(validate_http_url(&public, false).is_ok());
    }
}
