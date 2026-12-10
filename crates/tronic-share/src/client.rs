//! The sharing interface as a client: send a part, ask for its status,
//! withdraw it (`docs/SHARING_API.md`). Fixed timeouts, no redirects, HTTPS
//! except for a server on this computer (for tests and own servers there).

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{ShareError, SharedPart, MAX_PACKAGE_BYTES};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ANSWER: u64 = 64 * 1024;

/// What the server gives back for a new part: its number and a secret for
/// asking about it, kept only on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submission {
    pub id: String,
    pub token: String,
}

/// Where a part stands at the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Status {
    Submitted,
    InReview,
    Accepted {
        #[serde(default)]
        link: Option<String>,
    },
    Rejected {
        #[serde(default)]
        reason: Option<String>,
    },
    Withdrawn,
}

pub struct ShareClient {
    base: String,
    agent: ureq::Agent,
}

fn token_like(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// HTTPS, or HTTP to this computer only.
pub(crate) fn check_server(url: &str) -> Result<String, ShareError> {
    let parsed = url::Url::parse(url.trim()).map_err(|_| ShareError::BadServer)?;
    let local = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    let fine = match parsed.scheme() {
        "https" => parsed.host_str().is_some(),
        "http" => local,
        _ => false,
    };
    if !fine
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
    {
        return Err(ShareError::BadServer);
    }
    let mut base = parsed.to_string();
    if !base.ends_with('/') {
        base.push('/');
    }
    Ok(base)
}

impl ShareClient {
    pub fn new(server: &str) -> Result<Self, ShareError> {
        let base = check_server(server)?;
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(ureq::Proxy::try_from_env())
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .timeout_recv_body(Some(RESPONSE_TIMEOUT))
            .build()
            .into();
        Ok(Self { base, agent })
    }

    fn map_error(error: ureq::Error) -> ShareError {
        match error {
            ureq::Error::Timeout(_) => ShareError::Timeout,
            other => ShareError::Network {
                detail: other.to_string(),
            },
        }
    }

    fn read(response: ureq::http::Response<ureq::Body>) -> Result<(u16, String), ShareError> {
        let status = response.status().as_u16();
        let mut text = String::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_ANSWER)
            .read_to_string(&mut text)
            .map_err(|_| ShareError::BadAnswer)?;
        Ok((status, text))
    }

    /// Sends a part. The server answers 201 with `{ "id", "token" }`.
    pub fn submit(&self, part: &SharedPart) -> Result<Submission, ShareError> {
        let body = serde_json::to_string(part).map_err(|_| ShareError::BadAnswer)?;
        if body.len() > MAX_PACKAGE_BYTES {
            return Err(ShareError::TooLarge);
        }
        let response = self
            .agent
            .post(&format!("{}parts", self.base))
            .header("content-type", "application/json")
            .send(body)
            .map_err(Self::map_error)?;
        let (status, text) = Self::read(response)?;
        if !(200..300).contains(&status) {
            return Err(ShareError::Server { status });
        }
        let submission: Submission =
            serde_json::from_str(&text).map_err(|_| ShareError::BadAnswer)?;
        if !token_like(&submission.id) || !token_like(&submission.token) {
            return Err(ShareError::BadAnswer);
        }
        Ok(submission)
    }

    /// Asks where a part stands.
    pub fn status(&self, submission: &Submission) -> Result<Status, ShareError> {
        if !token_like(&submission.id) {
            return Err(ShareError::BadAnswer);
        }
        let response = self
            .agent
            .get(&format!("{}parts/{}/status", self.base, submission.id))
            .header("authorization", &format!("Bearer {}", submission.token))
            .call()
            .map_err(Self::map_error)?;
        let (status, text) = Self::read(response)?;
        if !(200..300).contains(&status) {
            return Err(ShareError::Server { status });
        }
        let found: Status = serde_json::from_str(&text).map_err(|_| ShareError::BadAnswer)?;
        // A link to show must be a web page of the server's kind.
        if let Status::Accepted { link: Some(link) } = &found {
            if !(link.starts_with("https://")
                || link.starts_with("http://localhost")
                || link.starts_with("http://127.0.0.1"))
            {
                return Ok(Status::Accepted { link: None });
            }
        }
        if let Status::Rejected {
            reason: Some(reason),
        } = &found
        {
            if reason.chars().count() > 2000 {
                return Ok(Status::Rejected {
                    reason: Some(reason.chars().take(2000).collect()),
                });
            }
        }
        Ok(found)
    }

    /// Takes a part back that is not accepted yet.
    pub fn withdraw(&self, submission: &Submission) -> Result<(), ShareError> {
        if !token_like(&submission.id) {
            return Err(ShareError::BadAnswer);
        }
        let response = self
            .agent
            .delete(&format!("{}parts/{}", self.base, submission.id))
            .header("authorization", &format!("Bearer {}", submission.token))
            .call()
            .map_err(Self::map_error)?;
        let (status, _) = Self::read(response)?;
        if !(200..300).contains(&status) {
            return Err(ShareError::Server { status });
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A server on this computer that answers each request with the next
    /// canned reply and reports what it got.
    fn server(replies: Vec<(u16, &'static str)>) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!(
            "http://127.0.0.1:{}/api/v1",
            listener.local_addr().unwrap().port()
        );
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    head.push_str(&line);
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut body_in = vec![0; length];
                reader.read_exact(&mut body_in).unwrap();
                head.push_str(&String::from_utf8_lossy(&body_in));
                sender.send(head).unwrap();
                let mut stream = stream;
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (address, receiver)
    }

    fn part() -> SharedPart {
        let symbol = serde_json::from_value(serde_json::json!({
            "id": "own:sensor", "name": "Sensor", "category": "custom", "kind": "part",
            "reference_prefix": "U", "default_value": "Sensor", "description": "",
            "graphics": [], "pins": [],
            "part": {}, "provenance": { "source": "Own library", "author": "User", "license": "x", "reviewed": false }
        }))
        .unwrap();
        crate::package(&symbol, None, None, None, None, "TronicCAD test").unwrap()
    }

    #[test]
    fn a_part_is_sent_asked_about_and_withdrawn() {
        let (address, requests) = server(vec![
            (201, r#"{"id":"p-17","token":"s3cr3t"}"#),
            (
                200,
                r#"{"status":"accepted","link":"https://troniccad.de/teile/17"}"#,
            ),
            (204, ""),
        ]);
        let client = ShareClient::new(&address).unwrap();
        let submission = client.submit(&part()).unwrap();
        assert_eq!(
            submission,
            Submission {
                id: "p-17".into(),
                token: "s3cr3t".into()
            }
        );
        let sent = requests.recv().unwrap();
        assert!(sent.starts_with("POST /api/v1/parts HTTP/1.1"), "{sent}");
        assert!(
            sent.contains(r#""format":"tronic-shared-part""#)
                && sent.contains(r#""license":"CC-BY-SA-4.0""#)
        );
        assert_eq!(
            client.status(&submission).unwrap(),
            Status::Accepted {
                link: Some("https://troniccad.de/teile/17".into())
            }
        );
        let asked = requests.recv().unwrap();
        assert!(
            asked.starts_with("GET /api/v1/parts/p-17/status"),
            "{asked}"
        );
        assert!(asked
            .to_ascii_lowercase()
            .contains("authorization: bearer s3cr3t"));
        client.withdraw(&submission).unwrap();
        assert!(requests
            .recv()
            .unwrap()
            .starts_with("DELETE /api/v1/parts/p-17 "));
    }

    #[test]
    fn bad_servers_and_answers_are_named() {
        for bad in [
            "http://troniccad.de/api",
            "ftp://x",
            "https://user:pw@x.de/",
            "not a url",
            "https://x.de/?a=1",
        ] {
            assert!(ShareClient::new(bad).is_err(), "{bad}");
        }
        assert_eq!(
            check_server("https://troniccad.de/api/v1").unwrap(),
            "https://troniccad.de/api/v1/"
        );
        let (address, _requests) = server(vec![
            (503, "{}"),
            (201, r#"{"id":"../etc","token":"x"}"#),
            (200, r#"{"status":"accepted","link":"javascript:alert(1)"}"#),
        ]);
        let client = ShareClient::new(&address).unwrap();
        assert_eq!(
            client.submit(&part()),
            Err(ShareError::Server { status: 503 })
        );
        assert_eq!(client.submit(&part()), Err(ShareError::BadAnswer));
        let submission = Submission {
            id: "p1".into(),
            token: "t".into(),
        };
        assert_eq!(
            client.status(&submission).unwrap(),
            Status::Accepted { link: None }
        );
        // Nothing listens there.
        let gone = ShareClient::new("http://127.0.0.1:9/").unwrap();
        assert!(matches!(
            gone.submit(&part()),
            Err(ShareError::Network { .. })
        ));
    }
}
