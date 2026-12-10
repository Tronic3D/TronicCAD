//! Prices and stock for the bill of materials. Settings without secrets are
//! app settings, keys live in the operating system's key store, consent and
//! stored answers in `prices.json` in the data folder. Nothing is asked
//! without the user's consent for that provider.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::State;
use tronic_prices::{
    bill_of_materials, cost, fetch, BomLine, CustomConfig, CustomProvider, DigiKeyConfig,
    DigiKeyProvider, LineCost, Lookup, MouserConfig, MouserProvider, Offer, PartQuery, PriceError,
    PriceProvider, PriceStore, TmeConfig, TmeProvider, DIGIKEY_URL, MAX_AGE_SECONDS, MOUSER_URL,
    TME_URL,
};
use tronic_project::store;

use crate::error::CommandError;
use crate::{locked, AppState};

const SETTINGS_KEY: &str = "price_providers";
const STORE_FILE: &str = "prices.json";
const KEYRING_VARIABLE: &str = "TRONICCAD_KEYRING_SERVICE";
const KEYRING_SERVICE: &str = "TronicCAD";
/// Where the providers are reached; tests point them at a local server.
const URL_VARIABLE: &str = "TRONICCAD_PRICES_URL";

impl From<PriceError> for CommandError {
    fn from(error: PriceError) -> Self {
        error
            .params()
            .into_iter()
            .fold(CommandError::new(error.code()), |e, (key, value)| {
                e.with(key, value)
            })
    }
}

/// An own price source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnSource {
    pub id: String,
    pub name: String,
    pub url: String,
}

/// Settings of the providers, without keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PriceSettings {
    pub digikey_account_id: String,
    pub digikey_site: String,
    pub digikey_currency: String,
    pub tme_country: String,
    pub tme_currency: String,
    pub own: Vec<OwnSource>,
}

impl Default for PriceSettings {
    fn default() -> Self {
        Self {
            digikey_account_id: String::new(),
            digikey_site: "DE".to_owned(),
            digikey_currency: "EUR".to_owned(),
            tme_country: "DE".to_owned(),
            tme_currency: "EUR".to_owned(),
            own: Vec::new(),
        }
    }
}

/// The secret fields of each provider, as names in the key store.
fn secret_fields(provider: &str) -> &'static [&'static str] {
    match provider {
        "mouser" => &["key"],
        "digikey" => &["client_id", "client_secret"],
        "tme" => &["token", "secret"],
        _ => &["key"],
    }
}

fn entry(provider: &str, field: &str) -> Result<keyring::Entry, CommandError> {
    let service = std::env::var(KEYRING_VARIABLE).unwrap_or_else(|_| KEYRING_SERVICE.to_owned());
    keyring::Entry::new(&service, &format!("prices:{provider}:{field}"))
        .map_err(|error| CommandError::new("prices.keyStore").with("detail", error))
}

fn secret(provider: &str, field: &str) -> Result<String, CommandError> {
    match entry(provider, field)?.get_password() {
        Ok(value) => Ok(value),
        Err(keyring::Error::NoEntry) => Ok(String::new()),
        Err(error) => Err(CommandError::new("prices.keyStore").with("detail", error)),
    }
}

fn set_secret(provider: &str, field: &str, value: &str) -> Result<(), CommandError> {
    let entry = entry(provider, field)?;
    let result = if value.trim().is_empty() {
        match entry.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other,
        }
    } else {
        entry.set_password(value.trim())
    };
    result.map_err(|error| CommandError::new("prices.keyStore").with("detail", error))
}

fn settings(state: &AppState) -> Result<PriceSettings, CommandError> {
    let stored = locked(&state.data)?.setting(SETTINGS_KEY)?;
    Ok(stored
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn store_path(state: &AppState) -> Option<PathBuf> {
    state.data_directory.as_ref().map(|d| d.join(STORE_FILE))
}

fn load_store(state: &AppState) -> PriceStore {
    store_path(state)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_store(state: &AppState, prices: &PriceStore) -> Result<(), CommandError> {
    let path = store_path(state).ok_or_else(|| CommandError::new("designer.noDataDirectory"))?;
    let bytes = serde_json::to_vec(prices).map_err(|_| CommandError::new("internal"))?;
    store::write_atomic(&path, &bytes)?;
    Ok(())
}

fn url(default: &str) -> String {
    std::env::var(URL_VARIABLE).unwrap_or_else(|_| default.to_owned())
}

/// The provider ready to ask, with the keys from the key store.
fn provider(state: &AppState, id: &str) -> Result<Box<dyn PriceProvider>, CommandError> {
    let s = settings(state)?;
    Ok(match id {
        "mouser" => Box::new(MouserProvider::new(MouserConfig {
            base_url: url(MOUSER_URL),
            key: secret(id, "key")?,
        })?),
        "digikey" => Box::new(DigiKeyProvider::new(DigiKeyConfig {
            base_url: url(DIGIKEY_URL),
            client_id: secret(id, "client_id")?,
            client_secret: secret(id, "client_secret")?,
            account_id: s.digikey_account_id,
            site: s.digikey_site,
            currency: s.digikey_currency,
        })?),
        "tme" => Box::new(TmeProvider::new(TmeConfig {
            base_url: url(TME_URL),
            token: secret(id, "token")?,
            secret: secret(id, "secret")?,
            country: s.tme_country,
            currency: s.tme_currency,
        })?),
        own => {
            let source = s
                .own
                .iter()
                .find(|source| format!("own:{}", source.id) == own)
                .ok_or_else(|| CommandError::new("prices.unknownProvider").with("id", own))?;
            let key = secret(own, "key")?;
            Box::new(CustomProvider::new(CustomConfig {
                url: source.url.clone(),
                key: (!key.is_empty()).then_some(key),
            })?)
        }
    })
}

/// A provider as the settings show it.
#[derive(Serialize)]
pub struct ProviderState {
    id: String,
    /// "mouser", "digikey", "tme" or "own".
    kind: &'static str,
    name: String,
    /// All keys are in the key store.
    ready: bool,
    consent: bool,
}

#[derive(Serialize)]
pub struct PriceSetup {
    settings: PriceSettings,
    providers: Vec<ProviderState>,
}

fn setup(state: &AppState) -> Result<PriceSetup, CommandError> {
    let s = settings(state)?;
    let prices = load_store(state);
    let ready = |id: &str| -> bool {
        let fields = secret_fields(id);
        let needed: &[&str] = if id.starts_with("own:") { &[] } else { fields };
        needed
            .iter()
            .all(|field| secret(id, field).is_ok_and(|v| !v.is_empty()))
    };
    let mut providers: Vec<ProviderState> = [
        ("mouser", "Mouser"),
        ("digikey", "Digi-Key"),
        ("tme", "TME"),
    ]
    .into_iter()
    .map(|(id, name)| ProviderState {
        id: id.to_owned(),
        kind: match id {
            "mouser" => "mouser",
            "digikey" => "digikey",
            _ => "tme",
        },
        name: name.to_owned(),
        ready: ready(id),
        consent: prices.allows(id),
    })
    .collect();
    for source in &s.own {
        let id = format!("own:{}", source.id);
        providers.push(ProviderState {
            ready: !source.url.trim().is_empty(),
            consent: prices.allows(&id),
            id,
            kind: "own",
            name: source.name.clone(),
        });
    }
    Ok(PriceSetup {
        settings: s,
        providers,
    })
}

#[tauri::command(async)]
pub fn prices_setup(state: State<'_, AppState>) -> Result<PriceSetup, CommandError> {
    setup(&state)
}

/// Stores settings, and the keys given; an empty key removes it, a missing
/// one stays as it is.
#[tauri::command(async)]
pub fn prices_configure(
    state: State<'_, AppState>,
    settings: PriceSettings,
    secrets: BTreeMap<String, BTreeMap<String, String>>,
) -> Result<PriceSetup, CommandError> {
    let mut settings = settings;
    for source in &mut settings.own {
        source.name = source.name.trim().to_owned();
        source.url = source.url.trim().to_owned();
        if source.id.trim().is_empty() {
            source.id = format!(
                "{:x}",
                time::OffsetDateTime::now_utc().unix_timestamp_nanos()
            );
        }
        if !(source.url.starts_with("https://") || source.url.starts_with("http://")) {
            return Err(CommandError::new("prices.invalidUrl").with("url", &source.url));
        }
    }
    // Consent and answers of a removed own source go with it.
    let before = self::settings(&state)?;
    let mut prices = load_store(&state);
    for gone in before
        .own
        .iter()
        .filter(|old| !settings.own.iter().any(|new| new.id == old.id))
    {
        prices.revoke(&format!("own:{}", gone.id));
    }
    save_store(&state, &prices)?;
    let text = serde_json::to_string(&settings).map_err(|_| CommandError::new("internal"))?;
    locked(&state.data)?.set_setting(SETTINGS_KEY, &text)?;
    for (provider, fields) in secrets {
        for (field, value) in fields {
            if secret_fields(&provider).contains(&field.as_str()) {
                set_secret(&provider, &field, &value)?;
            }
        }
    }
    setup(&state)
}

/// Agrees to ask a provider, or takes the consent back. Taking it back
/// forgets everything the provider answered.
#[tauri::command(async)]
pub fn prices_consent(
    state: State<'_, AppState>,
    provider: String,
    agree: bool,
) -> Result<PriceSetup, CommandError> {
    let mut prices = load_store(&state);
    if agree {
        prices.agree(&provider);
    } else {
        prices.revoke(&provider);
    }
    save_store(&state, &prices)?;
    setup(&state)
}

/// What one line costs at one provider, from stored answers.
#[derive(Serialize)]
pub struct LineQuote {
    /// Seconds since 1970 when the answer was fetched.
    fetched: u64,
    found: bool,
    cost: Option<LineCost>,
    offer: Option<Offer>,
}

#[derive(Serialize)]
pub struct BomRow {
    line: BomLine,
    quotes: BTreeMap<String, LineQuote>,
}

#[derive(Serialize)]
pub struct ProviderTotal {
    currency: String,
    total: f64,
    /// Lines with a part number but no price from this provider.
    missing: usize,
    /// More than one currency came back; the total is not meaningful.
    mixed: bool,
}

#[derive(Serialize)]
pub struct BomView {
    boards: u32,
    rows: Vec<BomRow>,
    totals: BTreeMap<String, ProviderTotal>,
    /// What a query sends: each part number with its quantity, nothing else.
    outgoing: Vec<PartQuery>,
}

fn queries(lines: &[BomLine], boards: u32) -> Vec<PartQuery> {
    lines
        .iter()
        .filter_map(|line| {
            Some(PartQuery {
                part_number: line.part_number.clone()?,
                quantity: line.quantity.saturating_mul(boards.max(1)),
            })
        })
        .collect()
}

fn view(lines: Vec<BomLine>, prices: &PriceStore, boards: u32) -> BomView {
    let outgoing = queries(&lines, boards);
    let mut totals: BTreeMap<String, ProviderTotal> = BTreeMap::new();
    let rows = lines
        .into_iter()
        .map(|line| {
            let mut quotes = BTreeMap::new();
            if let Some(number) = &line.part_number {
                for (provider, answers) in &prices.cache {
                    if !prices.allows(provider) {
                        continue;
                    }
                    let Some(cached) = answers.get(&number.trim().to_uppercase()) else {
                        continue;
                    };
                    let cost = cost(&line, &cached.lookup, boards);
                    let offer = match &cached.lookup {
                        Lookup::Found(offers) => cost.as_ref().and_then(|c| {
                            offers.iter().find(|o| o.currency == c.currency).cloned()
                        }),
                        Lookup::NotFound => None,
                    };
                    let total = totals.entry(provider.clone()).or_insert(ProviderTotal {
                        currency: String::new(),
                        total: 0.0,
                        missing: 0,
                        mixed: false,
                    });
                    match &cost {
                        Some(c) => {
                            if total.currency.is_empty() {
                                total.currency = c.currency.clone();
                            } else if total.currency != c.currency {
                                total.mixed = true;
                            }
                            total.total += c.total;
                        }
                        None => total.missing += 1,
                    }
                    quotes.insert(
                        provider.clone(),
                        LineQuote {
                            fetched: cached.fetched,
                            found: matches!(cached.lookup, Lookup::Found(_)),
                            cost,
                            offer,
                        },
                    );
                }
            }
            BomRow { line, quotes }
        })
        .collect();
    BomView {
        boards,
        rows,
        totals,
        outgoing,
    }
}

fn lines(state: &AppState) -> Result<Vec<BomLine>, CommandError> {
    state.with_session(|session| Ok(bill_of_materials(session.schematic())))
}

/// The bill of materials with what is already known; asks nobody.
#[tauri::command(async)]
pub fn prices_bom(state: State<'_, AppState>, boards: u32) -> Result<BomView, CommandError> {
    let lines = lines(&state)?;
    Ok(view(lines, &load_store(&state), boards))
}

fn now() -> u64 {
    u64::try_from(time::OffsetDateTime::now_utc().unix_timestamp()).unwrap_or(0)
}

/// Asks one provider about the part numbers of the bill of materials, with
/// the user's consent for it. Answers younger than a day are reused.
#[tauri::command(async)]
pub fn prices_fetch(
    state: State<'_, AppState>,
    provider: String,
    boards: u32,
) -> Result<BomView, CommandError> {
    let lines = lines(&state)?;
    let mut prices = load_store(&state);
    if !prices.allows(&provider) {
        return Err(PriceError::NoConsent.into());
    }
    let wanted = queries(&lines, boards);
    if !wanted.is_empty() {
        let source = self::provider(&state, &provider)?;
        let result = fetch(
            &mut prices,
            &provider,
            source.as_ref(),
            &wanted,
            now(),
            MAX_AGE_SECONDS,
        );
        // Answers that arrived are kept even if a later batch failed.
        save_store(&state, &prices)?;
        result?;
    }
    Ok(view(lines, &prices, boards))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tronic_prices::PriceBreak;

    fn line(part_number: Option<&str>, quantity: u32) -> BomLine {
        BomLine {
            references: vec!["R1".into()],
            value: "10k".into(),
            footprint: None,
            manufacturer: None,
            part_number: part_number.map(str::to_owned),
            quantity,
            parts: Vec::new(),
        }
    }

    #[test]
    fn only_part_numbers_and_quantities_go_out() {
        let lines = vec![line(Some("A-1"), 2), line(None, 5)];
        let out = queries(&lines, 3);
        assert_eq!(
            out,
            [PartQuery {
                part_number: "A-1".into(),
                quantity: 6
            }]
        );
        let json = serde_json::to_value(&out).unwrap_or_default();
        assert_eq!(
            json,
            serde_json::json!([{"part_number": "A-1", "quantity": 6}])
        );
    }

    #[test]
    fn totals_add_up_and_name_what_is_missing() {
        let mut prices = PriceStore::default();
        prices.agree("mouser");
        let offer = Offer {
            part_number: "A-1".into(),
            manufacturer: None,
            sku: None,
            stock: Some(100),
            lead_time: None,
            currency: "EUR".into(),
            breaks: vec![PriceBreak {
                quantity: 1,
                unit_price: 0.5,
            }],
            minimum: None,
            multiple: None,
            url: None,
        };
        let entries = prices.cache.entry("mouser".into()).or_default();
        entries.insert(
            "A-1".into(),
            tronic_prices::Cached {
                fetched: 10,
                lookup: Lookup::Found(vec![offer]),
            },
        );
        entries.insert(
            "B-2".into(),
            tronic_prices::Cached {
                fetched: 10,
                lookup: Lookup::NotFound,
            },
        );
        let v = view(
            vec![line(Some("a-1"), 2), line(Some("B-2"), 1), line(None, 1)],
            &prices,
            10,
        );
        let total = &v.totals["mouser"];
        assert!((total.total - 10.0).abs() < 1e-9);
        assert_eq!(
            (total.missing, total.currency.as_str(), total.mixed),
            (1, "EUR", false)
        );
        // Without consent stored answers are not shown.
        prices.consents.clear();
        assert!(view(vec![line(Some("A-1"), 1)], &prices, 1)
            .totals
            .is_empty());
    }
}
