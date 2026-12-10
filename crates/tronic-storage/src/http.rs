//! What the HTTP providers share: address rules and connection settings.

use std::io::Read;
use std::time::Duration;
use url::{Host, Url};

use crate::provider::StorageError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(1800);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(60);
/// A project file is limited to 512 MB, see `tronic_project::store`.
pub(crate) const MAX_OBJECT_BYTES: u64 = 600 * 1024 * 1024;
const MAX_ERROR_CHARS: usize = 300;

/// Plain http only to this computer, as for AI providers. Passwords and project
/// data would otherwise travel unencrypted.
pub fn checked_base(base: &str) -> Result<(String, bool), StorageError> {
    let url = Url::parse(base.trim()).map_err(|_| StorageError::InvalidUrl)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(StorageError::InvalidUrl);
    }
    let local = match url.host() {
        Some(Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => return Err(StorageError::InvalidUrl),
    };
    if !local && url.scheme() != "https" {
        return Err(StorageError::InsecureUrl);
    }
    Ok((url.as_str().trim_end_matches('/').to_owned(), local))
}

/// No redirects, so that an answer cannot send credentials or data elsewhere.
pub fn agent(local: bool) -> ureq::Agent {
    let proxy = if local {
        None
    } else {
        ureq::Proxy::try_from_env()
    };
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .allow_non_standard_methods(true)
        .proxy(proxy)
        // The certificates of the operating system: a company's own certificate
        // authority works once it is installed on the computer.
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_recv_body(Some(TRANSFER_TIMEOUT))
        .timeout_send_body(Some(TRANSFER_TIMEOUT))
        .build()
        .into()
}

/// Redirects followed by [`get_following`] at most.
const MAX_REDIRECTS: usize = 5;

/// Where a redirect from `current` to `location` may lead: only to https, and
/// only to the host of the first address or one of `trusted` (the host itself
/// or a subdomain of it). Anything else is refused, never followed.
pub fn redirect_target(
    current: &Url,
    first_host: &str,
    location: &str,
    trusted: &[&str],
) -> Result<Url, StorageError> {
    let next = current
        .join(location)
        .map_err(|_| StorageError::BadResponse)?;
    if next.scheme() != "https" || !next.username().is_empty() || next.password().is_some() {
        return Err(StorageError::InsecureUrl);
    }
    let host = next.host_str().unwrap_or_default().to_ascii_lowercase();
    let allowed = host == first_host.to_ascii_lowercase()
        || trusted.iter().any(|domain| {
            let domain = domain.to_ascii_lowercase();
            host == domain || host.ends_with(&format!(".{domain}"))
        });
    if allowed {
        Ok(next)
    } else {
        Err(StorageError::Server {
            status: 302,
            message: format!("redirect to {host} refused"),
        })
    }
}

/// A GET that follows redirects within [`redirect_target`], for public files
/// that are verified after the download (signed update manifests and their
/// hashes). GitHub release files answer with such a redirect. No credentials
/// are ever sent.
pub fn get_following(
    url: &str,
    trusted: &[&str],
) -> Result<ureq::http::Response<ureq::Body>, StorageError> {
    let (_, local) = checked_base(url)?;
    let mut current = Url::parse(url.trim()).map_err(|_| StorageError::InvalidUrl)?;
    let first_host = current.host_str().unwrap_or_default().to_owned();
    let agent = agent(local);
    for _ in 0..=MAX_REDIRECTS {
        let response = agent
            .get(current.as_str())
            .call()
            .map_err(|error| unreachable(&error))?;
        if !response.status().is_redirection() {
            return Ok(response);
        }
        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .ok_or(StorageError::BadResponse)?
            .to_owned();
        current = redirect_target(&current, &first_host, &location, trusted)?;
    }
    Err(StorageError::Server {
        status: 310,
        message: "too many redirects".to_owned(),
    })
}

pub(crate) fn unreachable(error: &ureq::Error) -> StorageError {
    StorageError::Unreachable(error.to_string())
}

pub(crate) fn read_body(
    response: &mut ureq::http::Response<ureq::Body>,
) -> Result<Vec<u8>, StorageError> {
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_OBJECT_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| StorageError::Unreachable(error.to_string()))?;
    Ok(bytes)
}

/// Never includes request headers, so credentials cannot reach a message this way.
pub(crate) fn status_error(status: u16, body: &[u8]) -> StorageError {
    match status {
        401 => StorageError::Unauthorized,
        403 => StorageError::Forbidden,
        413 | 507 => StorageError::QuotaExceeded,
        _ => StorageError::Server {
            status,
            message: String::from_utf8_lossy(body)
                .chars()
                .take(MAX_ERROR_CHARS)
                .collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_only_to_this_computer() {
        assert!(checked_base("http://127.0.0.1:8080/dav/").is_ok());
        assert_eq!(
            checked_base("https://s3.example.com").map(|b| b.1),
            Ok(false)
        );
        assert_eq!(
            checked_base("http://nas.local"),
            Err(StorageError::InsecureUrl)
        );
        assert_eq!(
            checked_base("http://localhost.example.com"),
            Err(StorageError::InsecureUrl)
        );
        assert_eq!(
            checked_base("https://a:b@example.com"),
            Err(StorageError::InvalidUrl)
        );
        assert_eq!(
            checked_base("ftp://localhost"),
            Err(StorageError::InvalidUrl)
        );
    }

    #[test]
    fn the_trailing_slash_does_not_matter() {
        assert_eq!(
            checked_base("http://localhost:1/x/").map(|b| b.0),
            Ok("http://localhost:1/x".to_owned())
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn redirects_only_to_https_on_trusted_hosts() {
        let start = Url::parse(
            "https://github.com/Tronic3D/TronicCAD/releases/latest/download/stable.json",
        )
        .unwrap();
        let trusted = ["githubusercontent.com"];
        let next = redirect_target(
            &start,
            "github.com",
            "https://release-assets.githubusercontent.com/a?b=1",
            &trusted,
        )
        .unwrap();
        assert_eq!(
            next.host_str(),
            Some("release-assets.githubusercontent.com")
        );
        // Relative to the current address, on the same host.
        let same = redirect_target(
            &start,
            "github.com",
            "/Tronic3D/TronicCAD/releases/download/v0.2.0/stable.json",
            &trusted,
        )
        .unwrap();
        assert_eq!(same.host_str(), Some("github.com"));
        assert_eq!(
            redirect_target(
                &start,
                "github.com",
                "http://release-assets.githubusercontent.com/a",
                &trusted
            ),
            Err(StorageError::InsecureUrl)
        );
        assert!(
            redirect_target(&start, "github.com", "https://evil.example.com/a", &trusted).is_err()
        );
        assert!(redirect_target(
            &start,
            "github.com",
            "https://githubusercontent.com.evil.com/a",
            &trusted
        )
        .is_err());
        assert!(redirect_target(
            &start,
            "github.com",
            "https://user:pw@github.com/a",
            &trusted
        )
        .is_err());
    }
}
