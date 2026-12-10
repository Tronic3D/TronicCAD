//! Translates messages of other programs, such as a storage tool or the AI
//! provider itself, into the language of the interface. Only the message text
//! goes out, and only after the user allowed it once for all such messages.

use crate::context::language_name;
use crate::provider::{ChatMessage, ChatRequest, Role};

/// Longer messages are not sent; nothing is shortened silently.
pub const MAX_MESSAGE_CHARS: usize = 4_000;

const SYSTEM: &str = "You translate error and status messages of computer programs. \
Translate the message the user sends into {language}. Keep names, numbers, units, \
file paths, addresses, codes and quoted text exactly as they are. Do not explain, \
do not add anything. Reply with the translation only.";

/// The request that translates `text` into the language of `language`, such
/// as "de-DE". None if the message is empty or too long.
pub fn translation_request(text: &str, language: &str) -> Option<ChatRequest> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_MESSAGE_CHARS {
        return None;
    }
    Some(ChatRequest {
        system: SYSTEM.replace("{language}", language_name(language)),
        messages: vec![ChatMessage {
            role: Role::User,
            content: text.to_owned(),
        }],
    })
}

/// The translation out of a model's answer: without a code fence or quotes
/// put around all of it.
pub fn translation_answer(answer: &str) -> String {
    let mut text = answer.trim();
    if let Some(inner) = text.strip_prefix("```") {
        let inner = inner.split_once('\n').map_or(inner, |(_, rest)| rest);
        text = inner.strip_suffix("```").unwrap_or(inner).trim();
    }
    for (open, close) in [('"', '"'), ('„', '“'), ('«', '»'), ('“', '”')] {
        if let Some(inner) = text.strip_prefix(open).and_then(|t| t.strip_suffix(close)) {
            if !inner.contains(open) && !inner.contains(close) {
                text = inner.trim();
            }
        }
    }
    text.to_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_request_holds_only_the_message_and_the_target_language() {
        let request = translation_request("  the provider rejected the key  ", "de-DE").unwrap();
        assert!(request.system.contains("into German"));
        assert_eq!(request.messages.len(), 1);
        assert_eq!(request.messages[0].content, "the provider rejected the key");
        assert!(translation_request("x", "zh-CN")
            .unwrap()
            .system
            .contains("Simplified Chinese"));
    }

    #[test]
    fn empty_or_too_long_messages_are_not_sent() {
        assert!(translation_request("   ", "de-DE").is_none());
        assert!(translation_request(&"a".repeat(MAX_MESSAGE_CHARS + 1), "de-DE").is_none());
        assert!(translation_request(&"a".repeat(MAX_MESSAGE_CHARS), "de-DE").is_some());
    }

    #[test]
    fn fences_and_quotes_around_the_answer_are_removed() {
        assert_eq!(
            translation_answer("  Schlüssel abgelehnt \n"),
            "Schlüssel abgelehnt"
        );
        assert_eq!(
            translation_answer("\"Schlüssel abgelehnt\""),
            "Schlüssel abgelehnt"
        );
        assert_eq!(translation_answer("„Datei fehlt“"), "Datei fehlt");
        assert_eq!(
            translation_answer("```text\nDatei fehlt\n```"),
            "Datei fehlt"
        );
        // Quotes inside stay.
        assert_eq!(
            translation_answer("\"a\" ist nicht \"b\""),
            "\"a\" ist nicht \"b\""
        );
    }
}
