//! The languages people can have it in.

use serde::{Deserialize, Serialize};

/// A language of the UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Language {
    En,
    /// Norwegian bokmål.
    #[default]
    Nb,
}

impl Language {
    /// The one a tag such as `nb-NO` asks for. Nynorsk and plain Norwegian
    /// are closer to bokmål than to English.
    #[must_use]
    pub fn from_tag(tag: &str) -> Option<Self> {
        let language = tag.trim().split(['-', '_']).next()?;
        match language.to_ascii_lowercase().as_str() {
            "en" => Some(Self::En),
            "nb" | "no" | "nn" => Some(Self::Nb),
            _ => None,
        }
    }

    /// The most wanted one of an `Accept-Language` header, if any is.
    #[must_use]
    pub fn from_header(header: &str) -> Option<Self> {
        let mut best: Option<(f32, Self)> = None;
        for item in header.split(',') {
            let (tag, weight) = item.split_once(';').unwrap_or((item, "q=1"));
            let quality = weight.trim().strip_prefix("q=");
            let quality = quality.and_then(|q| q.parse().ok()).unwrap_or(0.0);
            if let Some(language) = Self::from_tag(tag)
                && quality > best.map_or(0.0, |(best, _)| best)
            {
                best = Some((quality, language));
            }
        }
        best.map(|(_, language)| language)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_gets_the_language_it_most_wants() {
        for (header, language) in [
            ("nb-NO,nb;q=0.9,en;q=0.8", Some(Language::Nb)),
            ("en-GB,en;q=0.9,nb;q=0.8", Some(Language::En)),
            ("nn", Some(Language::Nb)),
            ("de, en;q=0.2, no;q=0.4", Some(Language::Nb)),
            ("de,en;q=0", None),
            ("", None),
        ] {
            assert_eq!(Language::from_header(header), language, "{header}");
        }
    }
}
