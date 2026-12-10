//! Prices, stock and lead times for the bill of materials.
//!
//! A `PriceProvider` asks one distributor about manufacturer part numbers.
//! Only part numbers leave the computer (and, where a distributor needs
//! them, quantities): never names of the project or the user, nets or the
//! schematic. Whether a provider may be asked at all is decided outside this
//! crate, by the user's consent per provider.
//! Specification: `docs/specs/next-version.md`, section N5.

mod bom;
mod custom;
mod digikey;
mod http;
mod mouser;
mod tme;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use bom::{bill_of_materials, cost, BomLine, LineCost};
mod store;

pub use custom::{CustomConfig, CustomProvider};
pub use digikey::{DigiKeyConfig, DigiKeyProvider, DIGIKEY_URL};
pub use mouser::{MouserConfig, MouserProvider, MOUSER_URL};
pub use store::{fetch, Cached, Fetched, PriceStore, MAX_AGE_SECONDS};
pub use tme::{TmeConfig, TmeProvider, TME_URL};

/// One part to ask about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartQuery {
    pub part_number: String,
    /// Wanted quantity; sent only where the distributor needs it.
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceBreak {
    /// From this quantity on.
    pub quantity: u32,
    pub unit_price: f64,
}

/// What one distributor offers for a part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub part_number: String,
    pub manufacturer: Option<String>,
    /// The distributor's own order number.
    pub sku: Option<String>,
    pub stock: Option<u64>,
    /// As the distributor states it, such as "12 weeks" or "P5W".
    pub lead_time: Option<String>,
    pub currency: String,
    pub breaks: Vec<PriceBreak>,
    pub minimum: Option<u32>,
    pub multiple: Option<u32>,
    /// The part's page at the distributor.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "offers", rename_all = "snake_case")]
pub enum Lookup {
    Found(Vec<Offer>),
    NotFound,
}

/// Answers by part number as asked.
pub type Answers = BTreeMap<String, Lookup>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PriceError {
    #[error("the user has not agreed to ask this provider")]
    NoConsent,
    #[error("the provider needs a key")]
    NoKey,
    #[error("the provider did not answer in time")]
    Timeout,
    #[error("the provider cannot be reached: {0}")]
    Network(String),
    #[error("the key was refused")]
    Unauthorized,
    #[error("too many requests")]
    RateLimited,
    #[error("the provider answered with status {0}")]
    Http(u16),
    #[error("the answer could not be read: {0}")]
    Invalid(String),
}

impl PriceError {
    /// Error code for the UI, which translates it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoConsent => "prices.noConsent",
            Self::NoKey => "prices.noKey",
            Self::Timeout => "prices.timeout",
            Self::Network(_) => "prices.network",
            Self::Unauthorized => "prices.unauthorized",
            Self::RateLimited => "prices.rateLimited",
            Self::Http(_) => "prices.http",
            Self::Invalid(_) => "prices.invalid",
        }
    }

    pub fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Network(detail) | Self::Invalid(detail) => vec![("detail", detail.clone())],
            Self::Http(status) => vec![("status", status.to_string())],
            _ => Vec::new(),
        }
    }
}

/// A distributor or an own price source.
pub trait PriceProvider: Send + Sync {
    /// Asks about the given parts. Parts the provider does not know come
    /// back as `NotFound`.
    fn query(&self, parts: &[PartQuery]) -> Result<Answers, PriceError>;
}

/// Compares part numbers as distributors do: case and blanks do not count.
pub(crate) fn same_part(a: &str, b: &str) -> bool {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_uppercase)
            .collect::<String>()
    };
    clean(a) == clean(b)
}

/// The number at the start of a text such as "1.234 In Stock" or "12 Weeks".
pub(crate) fn leading_number(text: &str) -> Option<u64> {
    let digits: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}
