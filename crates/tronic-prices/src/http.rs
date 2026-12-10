//! A small HTTP client for the providers: fixed timeouts, no redirects (a
//! key must not follow an answer elsewhere), and status codes as errors the
//! interface can name.

use std::io::Read;
use std::time::Duration;

use crate::PriceError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_ANSWER: u64 = 8 * 1024 * 1024;

pub(crate) struct Http {
    agent: ureq::Agent,
}

pub(crate) struct Answer {
    pub status: u16,
    pub text: String,
}

pub(crate) enum Body {
    None,
    Json(String),
    Form(String),
}

impl Http {
    pub fn new() -> Self {
        Self::with_timeout(RESPONSE_TIMEOUT)
    }

    /// With a shorter wait for an answer, for tests.
    pub fn with_timeout(response: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(ureq::Proxy::try_from_env())
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(response))
            .timeout_recv_body(Some(response))
            .build()
            .into();
        Self { agent }
    }

    fn map_error(error: ureq::Error) -> PriceError {
        match error {
            ureq::Error::Timeout(_) => PriceError::Timeout,
            other => PriceError::Network(other.to_string()),
        }
    }

    /// Sends a request and returns status and text, whatever the status.
    pub fn send(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, String)],
        body: Body,
    ) -> Result<Answer, PriceError> {
        let mut response = match (method, body) {
            ("GET", _) => {
                let mut call = self.agent.get(url);
                for (name, value) in headers {
                    call = call.header(*name, value);
                }
                call.call().map_err(Self::map_error)?
            }
            (_, body) => {
                let mut call = self.agent.post(url);
                for (name, value) in headers {
                    call = call.header(*name, value);
                }
                match body {
                    Body::Json(text) => call
                        .header("content-type", "application/json")
                        .send(text)
                        .map_err(Self::map_error)?,
                    Body::Form(text) => call
                        .header("content-type", "application/x-www-form-urlencoded")
                        .send(text)
                        .map_err(Self::map_error)?,
                    Body::None => call.send_empty().map_err(Self::map_error)?,
                }
            }
        };
        let status = response.status().as_u16();
        let mut text = String::new();
        response
            .body_mut()
            .as_reader()
            .take(MAX_ANSWER)
            .read_to_string(&mut text)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::TimedOut => PriceError::Timeout,
                _ => PriceError::Invalid(error.to_string()),
            })?;
        Ok(Answer { status, text })
    }
}

impl Answer {
    /// The status as an error, if it is one. `not_found_ok` lets 404 through
    /// for providers that answer an unknown part that way.
    pub fn check(&self, not_found_ok: bool) -> Result<(), PriceError> {
        match self.status {
            200..=299 => Ok(()),
            404 if not_found_ok => Ok(()),
            401 | 403 => Err(PriceError::Unauthorized),
            429 => Err(PriceError::RateLimited),
            status => Err(PriceError::Http(status)),
        }
    }

    pub fn json(&self) -> Result<serde_json::Value, PriceError> {
        serde_json::from_str(&self.text).map_err(|error| PriceError::Invalid(error.to_string()))
    }
}

/// `application/x-www-form-urlencoded` and query strings.
pub(crate) fn encode(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

/// Standard base64, for HTTP basic authentication.
pub(crate) fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The base address without a trailing slash.
pub(crate) fn base(url: &str) -> &str {
    url.trim().trim_end_matches('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_in_the_rfc() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(b"token:secret"), "dG9rZW46c2VjcmV0");
    }

    #[test]
    fn forms_are_encoded() {
        assert_eq!(
            encode(&[("a", "x y"), ("b[]", "1&2")]),
            "a=x+y&b%5B%5D=1%262"
        );
    }
}
