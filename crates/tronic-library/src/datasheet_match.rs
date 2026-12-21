//! Which datasheet belongs to a part: compares the part's type designations
//! with the words of a file name and of the first page
//! (docs/specs/datasheets.md). Only ever a suggestion; a person decides.

use std::collections::BTreeSet;

use serde::Serialize;

/// Package names say nothing about the part inside.
const PACKAGES: [&str; 34] = [
    "SOT", "SOD", "SOIC", "SO", "SOP", "SSOP", "TSSOP", "MSOP", "VSSOP", "HTSSOP", "QSOP", "QFP",
    "TQFP", "LQFP", "QFN", "VQFN", "WQFN", "UQFN", "DFN", "WDFN", "SON", "WSON", "DIP", "PDIP",
    "CDIP", "SIP", "TO", "DO", "BGA", "LGA", "PLCC", "SC", "DPAK", "WLCSP",
];
/// Shorter words are too common to tell a part.
const LEAST: usize = 4;
/// A shorter designation stands for its variants only from this length on.
const LEAST_STEM: usize = 5;
/// The longest ending of a variant, as in LM358 and LM358ADR2G.
const MOST_ENDING: usize = 6;

/// Where a designation was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    FirstPage,
    FileName,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Match {
    pub evidence: Evidence,
    /// The very same designation, not a variant of it.
    pub exact: bool,
    /// How much of the designation agrees.
    pub length: usize,
}

fn letters_before_digit(word: &str) -> &str {
    let end = word.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    &word[..end]
}

/// The words of a text, in capitals. Lists that name the series once, such as
/// `ATmega48A/88A/328`, give every full designation; `LM-358` gives `LM358`,
/// and `SN74HC595` also `74HC595`.
pub fn words(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut series = String::new();
    let mut before = String::new();
    let mut word = String::new();
    let mut take = |word: &mut String, separator: Option<char>| {
        if !word.is_empty() {
            let digit_first = word.starts_with(|c: char| c.is_ascii_digit());
            if digit_first && word.len() <= 7 {
                let letters_only = before.chars().all(|c| c.is_ascii_alphabetic());
                if (2..=4).contains(&before.len()) && letters_only {
                    found.insert(format!("{before}{word}"));
                }
                if !series.is_empty() {
                    found.insert(format!("{series}{word}"));
                }
            }
            let letters = letters_before_digit(word);
            if letters.len() >= 2 {
                series = letters.to_owned();
            }
            if let Some(plain) = word.strip_prefix("SN") {
                if plain.starts_with(|c: char| c.is_ascii_digit()) {
                    found.insert(plain.to_owned());
                }
            }
            found.insert(word.clone());
            before = std::mem::take(word);
        }
        // Only these carry a list on; anything else starts afresh.
        if !matches!(separator, Some('/' | '-')) {
            before.clear();
            series.clear();
        }
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            word.push(c.to_ascii_uppercase());
        } else {
            take(&mut word, Some(c));
        }
    }
    take(&mut word, None);
    found
}

fn is_package(word: &str) -> bool {
    let letters = letters_before_digit(word);
    PACKAGES.contains(&letters)
}

/// A value such as `100N`, `4K7`, `16MHZ` or `50V`.
fn is_value(word: &str) -> bool {
    let rest = word.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == word.len() {
        return false;
    }
    let unit: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
    let after = &rest[unit.len()..];
    let units = [
        "P", "N", "U", "M", "K", "R", "G", "F", "H", "V", "A", "W", "HZ", "PF", "NF", "UF", "MF",
        "NH", "UH", "MH", "KHZ", "MHZ", "GHZ", "MV", "KV", "MA", "UA", "MW", "MM", "X", "OHM",
        "KOHM", "MOHM",
    ];
    units.contains(&unit.as_str()) && after.len() <= 2
}

/// The designations among a part's names by which a datasheet can be told.
pub fn designations(names: &[&str]) -> BTreeSet<String> {
    names
        .iter()
        .flat_map(|name| words(name))
        .filter(|word| {
            word.len() >= LEAST
                && word.bytes().any(|b| b.is_ascii_digit())
                && word.bytes().any(|b| b.is_ascii_alphabetic())
                && !is_package(word)
                && !is_value(word)
        })
        .collect()
}

/// How far two designations agree: the same, or one is the other with an
/// ending that starts with a letter. LM358 is not LM3580.
fn agree(a: &str, b: &str) -> Option<(bool, usize)> {
    if a == b {
        return Some((true, a.len()));
    }
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let ending = long.strip_prefix(short)?;
    (short.len() >= LEAST_STEM
        && short.bytes().any(|b| b.is_ascii_digit())
        && ending.len() <= MOST_ENDING
        && ending.starts_with(|c: char| c.is_ascii_alphabetic()))
    .then_some((false, short.len()))
}

/// The best agreement of a part with one datasheet, if there is any.
pub fn best_match(
    designations: &BTreeSet<String>,
    file_name: &BTreeSet<String>,
    first_page: &BTreeSet<String>,
) -> Option<Match> {
    [
        (Evidence::FileName, file_name),
        (Evidence::FirstPage, first_page),
    ]
    .into_iter()
    .flat_map(|(evidence, words)| {
        designations.iter().flat_map(move |designation| {
            words.iter().filter_map(move |word| {
                agree(designation, word).map(|(exact, length)| Match {
                    evidence,
                    exact,
                    length,
                })
            })
        })
    })
    .max()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn fits(names: &[&str], file: &str, page: &str) -> Option<(Evidence, bool)> {
        best_match(&designations(names), &words(file), &words(page)).map(|m| (m.evidence, m.exact))
    }

    #[test]
    fn file_names_and_first_pages_name_the_part() {
        use Evidence::*;
        assert_eq!(fits(&["TSB192"], "DS_tsb192", ""), Some((FileName, true)));
        assert_eq!(fits(&["LM358DR"], "lm358-n", ""), Some((FileName, false)));
        assert_eq!(
            fits(
                &["NE555P"],
                "slfs022i",
                "xx555 Precision Timers NE555, SA555"
            ),
            Some((FirstPage, false))
        );
        assert_eq!(fits(&["74HC595"], "sn74hc595", ""), Some((FileName, true)));
        assert_eq!(fits(&["LM358"], "LM-358", ""), Some((FileName, true)));
        // The document number, as parts from an import are called.
        assert_eq!(
            fits(
                &["DS40002211A 100 QFP"],
                "ATmega640-1280-1281-2560-2561-Datasheet-DS40002211A",
                ""
            ),
            Some((FileName, true))
        );
    }

    #[test]
    fn lists_that_name_the_series_once_are_filled_in() {
        let file = "ATmega48A-PA-88A-PA-168A-PA-328-P-DS-DS40002061B";
        assert_eq!(
            fits(&["ATmega328P-PU"], file, ""),
            Some((Evidence::FileName, false))
        );
        assert!(words("ATmega640/1280/2560").contains("ATMEGA2560"));
        assert_eq!(
            fits(&["ATmega2560"], "x", "ATmega640/1280/2560"),
            Some((Evidence::FirstPage, true))
        );
    }

    #[test]
    fn values_packages_and_other_numbers_fit_nothing() {
        assert!(
            designations(&["R_0805", "100n", "4k7", "16MHz", "SOIC-8", "TO220", "Resistor"])
                .is_empty()
        );
        assert_eq!(fits(&["LM358"], "LM3580", "LM35"), None);
        assert_eq!(fits(&["LM358"], "SOT23", "Package SOIC8 100nF"), None);
        assert!(designations(&["1N4148"]).contains("1N4148"));
        assert!(designations(&["2N3904"]).contains("2N3904"));
    }

    #[test]
    fn the_file_name_counts_more_than_the_first_page() {
        let part = designations(&["LM358"]);
        let by_name = best_match(&part, &words("lm358a"), &words("")).unwrap();
        let by_page = best_match(&part, &words("x"), &words("LM358")).unwrap();
        assert!(by_name > by_page);
    }
}
