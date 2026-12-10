//! Mouser Search API: `POST /api/v1/search/partnumber?apiKey=…`, up to ten
//! part numbers per request, separated by `|`. Terms: data may be shown
//! "solely on your Application", with the user's own key.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::http::{base, encode, Body, Http};
use crate::{
    leading_number, same_part, Answers, Lookup, Offer, PartQuery, PriceBreak, PriceError,
    PriceProvider,
};

pub const MOUSER_URL: &str = "https://api.mouser.com";
const BATCH: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MouserConfig {
    pub base_url: String,
    pub key: String,
}

pub struct MouserProvider {
    config: MouserConfig,
    http: Http,
}

impl MouserProvider {
    /// Waits at most this long for an answer.
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.http = Http::with_timeout(timeout);
        self
    }

    pub fn new(config: MouserConfig) -> Result<Self, PriceError> {
        if config.key.trim().is_empty() {
            return Err(PriceError::NoKey);
        }
        Ok(Self {
            config,
            http: Http::new(),
        })
    }
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn number(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(leading_number))
        .and_then(|n| u32::try_from(n).ok())
}

/// A price such as "0,10 €" or "$1.234,50", for answers without a raw price.
fn parse_price(text: &str) -> Option<f64> {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .collect();
    let normal = match (kept.rfind(','), kept.rfind('.')) {
        (Some(comma), Some(dot)) if comma > dot => kept.replace('.', "").replace(',', "."),
        (Some(_), None) => kept.replace(',', "."),
        _ => kept.replace(',', ""),
    };
    normal.parse().ok()
}

pub(crate) fn offer(part: &Value) -> Option<Offer> {
    let part_number = text(&part["ManufacturerPartNumber"])?;
    let mut currency = String::new();
    let breaks = part["PriceBreaks"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|b| {
                    let unit_price = b["RawPrice"]
                        .as_f64()
                        .or_else(|| b["Price"].as_str().and_then(parse_price))?;
                    if currency.is_empty() {
                        currency = text(&b["Currency"]).unwrap_or_default();
                    }
                    Some(PriceBreak {
                        quantity: number(&b["Quantity"])?,
                        unit_price,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let stock = part["AvailabilityInStock"]
        .as_str()
        .and_then(leading_number)
        .or_else(|| part["Availability"].as_str().and_then(leading_number));
    Some(Offer {
        part_number,
        manufacturer: text(&part["Manufacturer"]),
        sku: text(&part["MouserPartNumber"]),
        stock,
        lead_time: text(&part["LeadTime"]),
        currency,
        breaks,
        minimum: number(&part["Min"]),
        multiple: number(&part["Mult"]),
        url: text(&part["ProductDetailUrl"]),
    })
}

impl PriceProvider for MouserProvider {
    fn query(&self, parts: &[PartQuery]) -> Result<Answers, PriceError> {
        let mut answers: Answers = BTreeMap::new();
        for batch in parts.chunks(BATCH) {
            let numbers: Vec<&str> = batch.iter().map(|p| p.part_number.as_str()).collect();
            let body = json!({
                "SearchByPartRequest": {
                    "mouserPartNumber": numbers.join("|"),
                    "partSearchOptions": "Exact",
                }
            });
            let url = format!(
                "{}/api/v1/search/partnumber?{}",
                base(&self.config.base_url),
                encode(&[("apiKey", self.config.key.as_str())])
            );
            let answer = self.http.send(
                "POST",
                &url,
                &[("accept", "application/json".into())],
                Body::Json(body.to_string()),
            )?;
            answer.check(false)?;
            let value = answer.json()?;
            if let Some(error) = value["Errors"].as_array().and_then(|e| e.first()) {
                let message = error["Message"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                return Err(
                    if message.contains("key") || message.contains("unique identifier") {
                        PriceError::Unauthorized
                    } else {
                        PriceError::Invalid(message)
                    },
                );
            }
            let offers: Vec<Offer> = value["SearchResults"]["Parts"]
                .as_array()
                .map(|parts| parts.iter().filter_map(offer).collect())
                .unwrap_or_default();
            for query in batch {
                let found: Vec<Offer> = offers
                    .iter()
                    .filter(|o| same_part(&o.part_number, &query.part_number))
                    .cloned()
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
        }
        Ok(answers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_in_any_notation() {
        assert_eq!(parse_price("0,10 €"), Some(0.10));
        assert_eq!(parse_price("$1,234.50"), Some(1234.5));
        assert_eq!(parse_price("1.234,50 €"), Some(1234.5));
        assert_eq!(parse_price("—"), None);
    }
}
