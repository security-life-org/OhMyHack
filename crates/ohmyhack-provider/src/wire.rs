//! Shared wire helpers: bounded body reads, endpoint validation, and retry-after.
//!
//! Every adapter uses these so response limits, host checks, and rate-limit
//! parsing behave identically across provider families.

use crate::error::ProviderError;
use reqwest::{Response, Url};
use std::time::Duration;

/// Hard cap on a non-streaming response body.
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Validates a provider base URL: HTTPS only, or plain HTTP to loopback.
///
/// Credentials, query strings, and fragments are rejected so a key can never be
/// smuggled into a URL that ends up in logs.
pub fn validate_base_url(raw: &str) -> Result<Url, ProviderError> {
    let invalid = || {
        ProviderError::Other(
            "provider base_url must be HTTPS or loopback HTTP, with no credentials, query, or fragment"
                .into(),
        )
    };
    let base = Url::parse(raw).map_err(|_| invalid())?;
    let loopback = matches!(base.host_str(), Some("127.0.0.1" | "[::1]"));
    if base.host().is_none()
        || !(base.scheme() == "https" || (base.scheme() == "http" && loopback))
        || !base.username().is_empty()
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(base)
}

/// Builds an endpoint by appending `suffix` to the base path.
pub fn endpoint(base: &Url, prefix_fallback: &str, suffix: &str) -> Result<Url, ProviderError> {
    let mut url = base.clone();
    let path = base.path().trim_end_matches('/');
    let prefix = if path.is_empty() {
        prefix_fallback
    } else {
        path
    };
    url.set_path(&format!("{prefix}{suffix}"));
    Ok(url)
}

/// Reads a response body into memory under a hard cap.
pub async fn read_capped_bytes(
    provider: &str,
    mut response: Response,
) -> Result<Vec<u8>, ProviderError> {
    let mut body = Vec::new();
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|error| transport_error(provider, error))?;
        let Some(chunk) = chunk else {
            break;
        };
        if chunk.len() > MAX_RESPONSE_BYTES.saturating_sub(body.len()) {
            return Err(ProviderError::InvalidResponse {
                provider: provider.into(),
                message: format!("response exceeds the {} byte limit", MAX_RESPONSE_BYTES),
            });
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Maps a transport failure without leaking request details.
pub fn transport_error(provider: &str, error: reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::Timeout {
            provider: provider.into(),
        }
    } else {
        ProviderError::Network {
            provider: provider.into(),
            message: "HTTP request failed".into(),
        }
    }
}

/// Parses `retry-after` in seconds.
pub fn retry_after_ms(response: &Response) -> Option<u64> {
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|seconds| seconds.saturating_mul(1000))
}

/// Maps a non-success HTTP status to a provider error.
pub fn status_error(provider: &str, response: &Response, detail: &str) -> Option<ProviderError> {
    let status = response.status();
    if status.is_success() {
        return None;
    }
    Some(match status.as_u16() {
        401 | 403 => ProviderError::Authentication {
            provider: provider.into(),
            message: format!("HTTP {status}"),
        },
        404 => ProviderError::ModelNotFound {
            provider: provider.into(),
            model: String::new(),
        },
        408 | 504 => ProviderError::Timeout {
            provider: provider.into(),
        },
        429 => ProviderError::RateLimited {
            provider: provider.into(),
            retry_after_ms: retry_after_ms(response),
        },
        _ => ProviderError::Network {
            provider: provider.into(),
            message: format!("HTTP {status}{detail}"),
        },
    })
}

/// Shared connect timeout for every adapter.
#[must_use]
pub const fn connect_timeout() -> Duration {
    Duration::from_secs(10)
}

/// Builds the HTTP client every adapter shares.
pub fn client(timeout: Duration) -> Result<reqwest::Client, ProviderError> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(connect_timeout())
        .timeout(timeout)
        .build()
        .map_err(|_| ProviderError::Other("could not initialize provider HTTP client".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls_are_restricted() {
        assert!(validate_base_url("https://api.example.com/v1").is_ok());
        assert!(validate_base_url("http://127.0.0.1:11434").is_ok());
        assert!(validate_base_url("http://api.example.com/v1").is_err());
        assert!(validate_base_url("https://user:pw@api.example.com").is_err());
        assert!(validate_base_url("https://api.example.com?key=1").is_err());
    }

    #[test]
    fn endpoints_join_prefixes() {
        let base = validate_base_url("http://127.0.0.1:11434").unwrap();
        assert_eq!(
            endpoint(&base, "/v1", "/chat/completions")
                .unwrap()
                .as_str(),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        let base = validate_base_url("https://gw.example/api/v1/").unwrap();
        assert_eq!(
            endpoint(&base, "", "/models").unwrap().path(),
            "/api/v1/models"
        );
    }
}
