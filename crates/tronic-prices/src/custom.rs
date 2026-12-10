//! An own price source: any server that speaks TronicCAD's small price
//! interface, such as a company's parts database or a self-hosted bridge to
//! another distributor. Format: `docs/specs/prices.md`.
//!
//! Request: `POST <url>` with `{"format": 1, "parts": [{"part_number": "…", "quantity": 10}]}`
//! and, if a key is set, `Authorization: Bearer <key>`.
//! Answer: `{"parts": [{"part_number": "…", "offers": [Offer, …]}]}`; a part
//! without offers was not found.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::json;

use crate::http::{Body, Http};
use crate::{same_part, Answers, Lookup, Offer, PartQuery, PriceError, PriceProvider};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomConfig {
    pub url: String,
    /// Optional; sent as a bearer token.
    pub key: Option<String>,
}

pub struct CustomProvider {
    config: CustomConfig,
    http: Http,
}

#[derive(Deserialize)]
struct Reply {
    parts: Vec<ReplyPart>,
}

#[derive(Deserialize)]
struct ReplyPart {
    part_number: String,
    #[serde(default)]
    offers: Vec<Offer>,
}

impl CustomProvider {
    /// Waits at most this long for an answer.
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.http = Http::with_timeout(timeout);
        self
    }

    pub fn new(config: CustomConfig) -> Result<Self, PriceError> {
        let url = config.url.trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(PriceError::Invalid(
                "the address must start with https://".into(),
            ));
        }
        Ok(Self {
            config,
            http: Http::new(),
        })
    }
}

impl PriceProvider for CustomProvider {
    fn query(&self, parts: &[PartQuery]) -> Result<Answers, PriceError> {
        let body = json!({ "format": 1, "parts": parts });
        let mut headers = vec![("accept", "application/json".to_owned())];
        if let Some(key) = self.config.key.as_deref().filter(|k| !k.trim().is_empty()) {
            headers.push(("authorization", format!("Bearer {}", key.trim())));
        }
        let answer = self.http.send(
            "POST",
            self.config.url.trim(),
            &headers,
            Body::Json(body.to_string()),
        )?;
        answer.check(false)?;
        let reply: Reply = serde_json::from_str(&answer.text)
            .map_err(|error| PriceError::Invalid(error.to_string()))?;
        let mut answers: Answers = BTreeMap::new();
        for query in parts {
            let found: Vec<Offer> = reply
                .parts
                .iter()
                .filter(|p| same_part(&p.part_number, &query.part_number))
                .flat_map(|p| p.offers.iter().cloned())
                .collect();
            answers.insert(
                query.part_number.clone(),
                if found.is_empty() {
                    Lookup::NotFound
                } else {
                    Lookup::Found(found)
                },
            );
        }
        Ok(answers)
    }
}
