//! Consent per provider and answers kept with the time they were fetched.
//! Without consent nothing is asked; revoking consent forgets the answers,
//! as TME's terms ask when access ends. The store is plain data; the
//! application keeps it in its data folder.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{Answers, Lookup, PartQuery, PriceError, PriceProvider};

/// Answers older than a day are asked again. Digi-Key's own search data can
/// be a day old as well.
pub const MAX_AGE_SECONDS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cached {
    /// Seconds since 1970, UTC.
    pub fetched: u64,
    pub lookup: Lookup,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PriceStore {
    /// Providers the user agreed to ask.
    pub consents: BTreeSet<String>,
    /// Provider, then part number in upper case.
    pub cache: BTreeMap<String, BTreeMap<String, Cached>>,
}

impl PriceStore {
    pub fn agree(&mut self, provider: &str) {
        self.consents.insert(provider.to_owned());
    }

    /// Takes consent back and forgets everything that provider answered.
    pub fn revoke(&mut self, provider: &str) {
        self.consents.remove(provider);
        self.cache.remove(provider);
    }

    pub fn allows(&self, provider: &str) -> bool {
        self.consents.contains(provider)
    }
}

/// What one fetch brought, with the age of each answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fetched {
    pub answers: BTreeMap<String, Cached>,
    /// How many parts were actually asked; the rest came from the store.
    pub asked: usize,
}

fn key(part_number: &str) -> String {
    part_number.trim().to_uppercase()
}

/// Answers for the parts from one provider: from the store while younger
/// than `max_age`, the rest asked, but only with the user's consent.
pub fn fetch(
    store: &mut PriceStore,
    provider_id: &str,
    provider: &dyn PriceProvider,
    parts: &[PartQuery],
    now: u64,
    max_age: u64,
) -> Result<Fetched, PriceError> {
    if !store.allows(provider_id) {
        return Err(PriceError::NoConsent);
    }
    let cached = store.cache.entry(provider_id.to_owned()).or_default();
    let fresh = |entry: &Cached| now.saturating_sub(entry.fetched) < max_age;
    let missing: Vec<PartQuery> = parts
        .iter()
        .filter(|part| !cached.get(&key(&part.part_number)).is_some_and(fresh))
        .cloned()
        .collect();
    if !missing.is_empty() {
        let answers: Answers = provider.query(&missing)?;
        for (part_number, lookup) in answers {
            cached.insert(
                key(&part_number),
                Cached {
                    fetched: now,
                    lookup,
                },
            );
        }
    }
    let answers = parts
        .iter()
        .filter_map(|part| {
            cached
                .get(&key(&part.part_number))
                .map(|entry| (part.part_number.clone(), entry.clone()))
        })
        .collect();
    Ok(Fetched {
        answers,
        asked: missing.len(),
    })
}
