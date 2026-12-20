//! Syntax overrides are independent of recovery sessions and imported theme paths.
use super::Store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;

const FILE: &str = "styles-v1.json";
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TokenStyle {
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    // Notepad++ fontStyle bits. None inherits the theme, zero explicitly clears all four.
    pub font: Option<u8>,
}

impl TokenStyle {
    pub fn overlay(self, specific: Self) -> Self {
        Self {
            foreground: specific.foreground.or(self.foreground),
            background: specific.background.or(self.background),
            font: specific.font.or(self.font),
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette(BTreeMap<String, BTreeMap<String, TokenStyle>>);

impl Palette {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, language: &str, token: &str) -> TokenStyle {
        self.0
            .get(language)
            .and_then(|table| table.get(token))
            .copied()
            .unwrap_or_default()
    }

    pub fn effective(&self, language: &str, token: &str) -> TokenStyle {
        self.get("", token).overlay(self.get(language, token))
    }

    pub fn set(&mut self, language: &str, token: &str, style: TokenStyle) {
        if style == TokenStyle::default() {
            if let Some(table) = self.0.get_mut(language) {
                table.remove(token);
                if table.is_empty() {
                    self.0.remove(language);
                }
            }
        } else {
            self.0
                .entry(language.to_owned())
                .or_default()
                .insert(token.to_owned(), style);
        }
    }

    fn validate(&self) -> io::Result<()> {
        for (language, table) in &self.0 {
            if language.len() > 256
                || table.iter().any(|(token, s)| {
                    token.len() > 64
                        || s.foreground.is_some_and(|x| x > 0xffffff)
                        || s.background.is_some_and(|x| x > 0xffffff)
                        || s.font.is_some_and(|x| x > 15)
                })
            {
                return Err(io::Error::other("Invalid syntax style"));
            }
        }
        Ok(())
    }
}

impl Store {
    pub fn styles(&self) -> io::Result<Palette> {
        let palette: Palette = self.read_bounded(FILE, MAX_BYTES)?;
        palette.validate()?;
        Ok(palette)
    }

    pub fn save_styles(&self, palette: &Palette) -> io::Result<()> {
        palette.validate()?;
        self.write_bounded(FILE, palette, MAX_BYTES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styles_round_trip_inherit_and_reject_invalid_updates() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().into()).unwrap().store;
        let mut palette = db.styles().unwrap();
        assert!(palette.is_empty());
        let global = TokenStyle {
            foreground: Some(0),
            background: Some(0xffcc00),
            font: Some(15),
        };
        palette.set("", "keyword", global);
        palette.set(
            "rust",
            "keyword",
            TokenStyle {
                font: Some(0),
                ..Default::default()
            },
        );
        db.save_styles(&palette).unwrap();
        assert_eq!(db.styles().unwrap(), palette);
        assert_eq!(
            palette.effective("rust", "keyword"),
            TokenStyle {
                font: Some(0),
                ..global
            }
        );
        assert_eq!(palette.effective("cpp", "keyword"), global);
        palette.set(
            "rust",
            "keyword",
            TokenStyle {
                font: Some(16),
                ..global
            },
        );
        assert!(db.save_styles(&palette).is_err());
        assert_eq!(db.styles().unwrap().get("rust", "keyword").font, Some(0));
        palette.set("rust", "keyword", TokenStyle::default());
        assert_eq!(palette.effective("rust", "keyword"), global);
        palette.set("", "keyword", TokenStyle::default());
        assert!(palette.is_empty());
    }
}
