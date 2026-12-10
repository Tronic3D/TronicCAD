//! TME API v2. A token from token and secret (`POST /auth/token`, basic
//! authentication), then `GET /products?mpns[]=…` to find TME's symbols for
//! the manufacturer part numbers, then `GET /products/data` for prices and
//! stock, up to 50 per request. Terms: show "powered by TME.eu" and that the
//! data comes without guarantee; delete stored data when access ends.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::http::{base, base64, encode, Body, Http};
use crate::{same_part, Answers, Lookup, Offer, PartQuery, PriceBreak, PriceError, PriceProvider};

pub const TME_URL: &str = "https://api.tme.eu";
const BATCH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TmeConfig {
    pub base_url: String,
    pub token: String,
    pub secret: String,
    /// Two letters, such as "DE".
    pub country: String,
    /// Three letters, such as "EUR".
    pub currency: String,
}

pub struct TmeProvider {
    config: TmeConfig,
    http: Http,
    token: Mutex<Option<(String, Instant)>>,
}

impl TmeProvider {
    /// Waits at most this long for an answer.
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.http = Http::with_timeout(timeout);
        self
    }

    pub fn new(config: TmeConfig) -> Result<Self, PriceError> {
        if config.token.trim().is_empty() || config.secret.trim().is_empty() {
            return Err(PriceError::NoKey);
        }
        Ok(Self {
            config,
            http: Http::new(),
            token: Mutex::new(None),
        })
    }

    fn access(&self) -> Result<String, PriceError> {
        let mut slot = self
            .token
            .lock()
            .map_err(|_| PriceError::Invalid("lock".into()))?;
        if let Some((token, until)) = slot.as_ref() {
            if Instant::now() < *until {
                return Ok(token.clone());
            }
        }
        let basic = base64(
            format!("{}:{}", self.config.token.trim(), self.config.secret.trim()).as_bytes(),
        );
        let url = format!("{}/auth/token", base(&self.config.base_url));
        let answer = self.http.send(
            "POST",
            &url,
            &[("authorization", format!("Basic {basic}"))],
            Body::Form(encode(&[("grant_type", "client_credentials")])),
        )?;
        answer.check(false)?;
        let value = answer.json()?;
        let token = value["access_token"]
            .as_str()
            .ok_or_else(|| PriceError::Invalid("no access_token".into()))?
            .to_owned();
        let seconds = value["expires_in"].as_u64().unwrap_or(300);
        let until = Instant::now() + Duration::from_secs(seconds.saturating_sub(20).max(1));
        *slot = Some((token.clone(), until));
        Ok(token)
    }

    fn get(&self, path: &str, pairs: &[(&str, &str)], token: &str) -> Result<Value, PriceError> {
        let url = format!("{}{path}?{}", base(&self.config.base_url), encode(pairs));
        let answer = self.http.send(
            "GET",
            &url,
            &[
                ("authorization", format!("Bearer {token}")),
                ("accept", "application/json".to_owned()),
            ],
            Body::None,
        )?;
        answer.check(false)?;
        let value = answer.json()?;
        if value["status"]
            .as_str()
            .is_some_and(|status| status != "OK")
        {
            return Err(PriceError::Invalid(value["status"].to_string()));
        }
        Ok(value)
    }
}

impl PriceProvider for TmeProvider {
    fn query(&self, parts: &[PartQuery]) -> Result<Answers, PriceError> {
        let token = self.access()?;
        let mut answers: Answers = BTreeMap::new();
        for batch in parts.chunks(BATCH) {
            // TME's own symbols for the manufacturer part numbers.
            let mut pairs: Vec<(&str, &str)> = vec![("country", self.config.country.as_str())];
            pairs.extend(batch.iter().map(|p| ("mpns[]", p.part_number.as_str())));
            let products = self.get("/products", &pairs, &token)?;
            let mut symbols: Vec<(String, Value)> = Vec::new();
            for product in products["data"]["elements"]
                .as_array()
                .cloned()
                .unwrap_or_default()
            {
                if let Some(symbol) = product["symbol"].as_str() {
                    symbols.push((symbol.to_owned(), product));
                }
            }
            let mut data: BTreeMap<String, Value> = BTreeMap::new();
            if !symbols.is_empty() {
                let mut pairs: Vec<(&str, &str)> = vec![
                    ("country", self.config.country.as_str()),
                    ("currency", self.config.currency.as_str()),
                    ("scope[]", "prices"),
                    ("scope[]", "stock"),
                ];
                pairs.extend(
                    symbols
                        .iter()
                        .map(|(symbol, _)| ("symbols[]", symbol.as_str())),
                );
                let values = self.get("/products/data", &pairs, &token)?;
                for element in values["data"]["elements"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                {
                    if let Some(symbol) = element["symbol"].as_str() {
                        data.insert(symbol.to_owned(), element);
                    }
                }
            }
            for query in batch {
                let mut found = Vec::new();
                for (symbol, product) in &symbols {
                    let names: Vec<&str> = product["manufacturer_symbols"]
                        .as_array()
                        .map(|list| list.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    if !names.iter().any(|name| same_part(name, &query.part_number)) {
                        continue;
                    }
                    let values = data.get(symbol).cloned().unwrap_or(Value::Null);
                    found.push(Offer {
                        part_number: query.part_number.clone(),
                        manufacturer: product["manufacturer"]["name"].as_str().map(str::to_owned),
                        sku: Some(symbol.clone()),
                        stock: values["stock_quantity"].as_f64().map(|n| n as u64),
                        lead_time: None,
                        currency: values["prices"]["currency"]
                            .as_str()
                            .unwrap_or(&self.config.currency)
                            .to_owned(),
                        breaks: values["prices"]["elements"]
                            .as_array()
                            .map(|list| {
                                list.iter()
                                    .filter_map(|b| {
                                        Some(PriceBreak {
                                            quantity: b["amount"].as_f64()? as u32,
                                            unit_price: b["price"].as_f64()?,
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        minimum: product["minimal_amount"].as_f64().map(|n| n as u32),
                        multiple: product["multiples"].as_f64().map(|n| n as u32),
                        url: Some(format!(
                            "https://www.tme.eu/details/{}",
                            symbol.to_ascii_lowercase()
                        )),
                    });
                }
                answers.insert(
                    query.part_number.clone(),
                    if found.is_empty() {
                        Lookup::NotFound
                    } else {
                        Lookup::Found(found)
                    },
                );
            }
        }
        Ok(answers)
    }
}
