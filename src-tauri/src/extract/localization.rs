//! Game texts from `resource/csgo_<language>.txt` (KeyValues: `lang { Tokens { ... } }`).

use std::collections::HashMap;

use super::ExtractError;
use crate::keyvalues;

#[derive(Debug, Default)]
pub struct Localization {
    /// Lower-case token without `#` -> text.
    tokens: HashMap<String, String>,
}

impl Localization {
    pub fn parse(text: &str) -> Result<Self, ExtractError> {
        let doc = keyvalues::parse(text)
            .map_err(|e| ExtractError::format("localization", e.to_string()))?;
        let tokens = doc
            .path(&["lang", "Tokens"])
            .ok_or_else(|| ExtractError::format("localization", "missing lang/Tokens"))?;
        let map = tokens
            .entries()
            .iter()
            // Translated files keep the English source as "[english]Token"
            .filter(|(k, _)| !k.starts_with("[english]"))
            .filter_map(|(k, v)| Some((k.to_ascii_lowercase(), v.as_str()?.to_owned())))
            .collect();
        Ok(Self { tokens: map })
    }

    /// Looks up `#Token` or `Token`, case-insensitively.
    pub fn get(&self, token: &str) -> Option<&str> {
        self.tokens.get(&normalize_token(token)).map(String::as_str)
    }
}

/// `#SFUI_Foo` -> `sfui_foo`, the key used in [`crate::schema::Schema::strings`].
pub fn normalize_token(token: &str) -> String {
    token.trim_start_matches('#').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tokens_and_skips_english_copies() {
        let text = r#""lang" { "Language" "Turkish" "Tokens" {
            "SFUI_MouseSensitivity" "Fare Hassasiyeti"
            "[english]SFUI_MouseSensitivity" "Mouse Sensitivity"
            "Quote" "say \"hi\""
        } }"#;
        let loc = Localization::parse(text).unwrap();
        assert_eq!(loc.get("#sfui_mousesensitivity"), Some("Fare Hassasiyeti"));
        assert_eq!(loc.get("Quote"), Some("say \"hi\""));
        assert_eq!(loc.tokens.len(), 2);
        assert!(Localization::parse("\"x\" {}").is_err());
    }
}
