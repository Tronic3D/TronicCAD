//! Digi-Key Product Information v4. A token from the client credentials
//! (`POST /v1/oauth2/token`), then `GET /products/v4/search/{part}/productdetails`
//! per part. With this kind of token Digi-Key asks for the account id.
//! Terms: Digi-Key must be named as the source, and its data must not be
//! mixed with others without telling them apart.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::http::{base, encode, Body, Http};
use crate::{same_part, Answers, Lookup, Offer, PartQuery, PriceBreak, PriceError, PriceProvider};

pub const DIGIKEY_URL: &str = "https://api.digikey.com";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigiKeyConfig {
    pub base_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub account_id: String,
    /// Two letters, such as "DE".
    pub site: String,
    /// Three letters, such as "EUR".
    pub currency: String,
}

pub struct DigiKeyProvider {
    config: DigiKeyConfig,
    http: Http,
    token: Mutex<Option<(String, Instant)>>,
}

impl DigiKeyProvider {
    /// Waits at most this long for an answer.
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.http = Http::with_timeout(timeout);
        self
    }

    pub fn new(config: DigiKeyConfig) -> Result<Self, PriceError> {
        if config.client_id.trim().is_empty() || config.client_secret.trim().is_empty() {
            return Err(PriceError::NoKey);
        }
        Ok(Self {
            config,
            http: Http::new(),
            token: Mutex::new(None),
        })
    }

    fn token(&self) -> Result<String, PriceError> {
        let mut slot = self
            .token
            .lock()
            .map_err(|_| PriceError::Invalid("lock".into()))?;
        if let Some((token, until)) = slot.as_ref() {
            if Instant::now() < *until {
                return Ok(token.clone());
            }
        }
        let form = encode(&[
            ("client_id", self.config.client_id.as_str()),
            ("client_secret", self.config.client_secret.as_str()),
            ("grant_type", "client_credentials"),
        ]);
        let url = format!("{}/v1/oauth2/token", base(&self.config.base_url));
        let answer = self.http.send("POST", &url, &[], Body::Form(form))?;
        answer.check(false)?;
        let value = answer.json()?;
        let token = value["access_token"]
            .as_str()
            .ok_or_else(|| PriceError::Invalid("no access_token".into()))?
            .to_owned();
        let seconds = value["expires_in"].as_u64().unwrap_or(600);
        // A little early, so a token does not run out during a request.
        let until = Instant::now() + Duration::from_secs(seconds.saturating_sub(30).max(1));
        *slot = Some((token.clone(), until));
        Ok(token)
    }
}

fn offers(details: &Value, currency: &str) -> Vec<Offer> {
    let product = &details["Product"];
    let Some(part_number) = product["ManufacturerProductNumber"].as_str() else {
        return Vec::new();
    };
    let currency = details["SearchLocaleUsed"]["Currency"]
        .as_str()
        .unwrap_or(currency)
        .to_owned();
    let lead_time = product["ManufacturerLeadWeeks"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(|weeks| format!("{weeks} weeks"));
    let stock = product["QuantityAvailable"].as_u64();
    let variations = product["ProductVariations"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    variations
        .iter()
        .map(|variation| Offer {
            part_number: part_number.to_owned(),
            manufacturer: product["Manufacturer"]["Name"].as_str().map(str::to_owned),
            sku: variation["DigiKeyProductNumber"]
                .as_str()
                .map(str::to_owned),
            stock: variation["QuantityAvailableforPackageType"]
                .as_u64()
                .or(stock),
            lead_time: lead_time.clone(),
            currency: currency.clone(),
            breaks: variation["StandardPricing"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|b| {
                            Some(PriceBreak {
                                quantity: u32::try_from(b["BreakQuantity"].as_u64()?).ok()?,
                                unit_price: b["UnitPrice"].as_f64()?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            minimum: variation["MinimumOrderQuantity"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok()),
            multiple: None,
            url: product["ProductUrl"].as_str().map(str::to_owned),
        })
        .collect()
}

impl PriceProvider for DigiKeyProvider {
    fn query(&self, parts: &[PartQuery]) -> Result<Answers, PriceError> {
        let token = self.token()?;
        let mut answers: Answers = BTreeMap::new();
        for part in parts {
            let path: String =
                url::form_urlencoded::byte_serialize(part.part_number.as_bytes()).collect();
            let url = format!(
                "{}/products/v4/search/{}/productdetails",
                base(&self.config.base_url),
                path.replace('+', "%20")
            );
            let mut headers = vec![
                ("authorization", format!("Bearer {token}")),
                ("x-digikey-client-id", self.config.client_id.clone()),
                ("x-digikey-locale-site", self.config.site.clone()),
                ("x-digikey-locale-language", "en".to_owned()),
                ("x-digikey-locale-currency", self.config.currency.clone()),
                ("accept", "application/json".to_owned()),
            ];
            if !self.config.account_id.trim().is_empty() {
                headers.push(("x-digikey-account-id", self.config.account_id.clone()));
            }
            let answer = self.http.send("GET", &url, &headers, Body::None)?;
            answer.check(true)?;
            let found: Vec<Offer> = if answer.status == 404 {
                Vec::new()
            } else {
                offers(&answer.json()?, &self.config.currency)
                    .into_iter()
                    .filter(|o| same_part(&o.part_number, &part.part_number))
                    .collect()
            };
            answers.insert(
                part.part_number.clone(),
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
