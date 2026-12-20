use super::Preferences;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

macro_rules! modes {
    ($($engine:ident $id:literal => $label:literal [$($ext:literal),*]),* $(,)?) => {
        const IDS: &[&str] = &[$($id,)*];
    };
}
include!("../../language_modes.rs");

/// Persist names, never menu positions. An unknown mode falls back to Automatic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Language(usize);

impl Language {
    pub fn from_id(id: &str) -> Self {
        Self(IDS.iter().position(|&s| s == id).unwrap_or_default())
    }
    pub fn id(self) -> &'static str {
        IDS[self.0]
    }
}
impl Serialize for Language {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::from_id(&String::deserialize(d)?))
    }
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabLayout {
    #[default]
    Single,
    MultiLine,
    Vertical,
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NewEnding {
    #[default]
    Lf,
    Crlf,
    Cr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Indentation {
    pub width: u8,
    pub tabs: bool,
}

// Zero inherits. The magnitude is the width and a negative sign selects hard tabs.
// Keep the hot preference snapshot allocation-free, even with all modes customized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanguageIndents([i8; IDS.len()]);
impl Default for LanguageIndents {
    fn default() -> Self {
        Self([0; IDS.len()])
    }
}
impl LanguageIndents {
    pub fn get(&self, language: Language) -> Option<Indentation> {
        let v = self.0[language.0];
        (v != 0).then_some(Indentation {
            width: v.unsigned_abs(),
            tabs: v < 0,
        })
    }
    pub fn set(&mut self, language: Language, setting: Option<Indentation>) {
        if language == Language::default() {
            return;
        }
        self.0[language.0] = match setting {
            Some(i) if (1..=16).contains(&i.width) => {
                if i.tabs {
                    -(i.width as i8)
                } else {
                    i.width as i8
                }
            }
            _ => 0,
        };
    }
}
impl Serialize for LanguageIndents {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(
            IDS.iter()
                .enumerate()
                .filter_map(|(i, id)| self.get(Language(i)).map(|indent| (id, indent))),
        )
    }
}
impl<'de> Deserialize<'de> for LanguageIndents {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut settings = Self::default();
        for (id, value) in BTreeMap::<String, Indentation>::deserialize(d)? {
            settings.set(Language::from_id(&id), Some(value));
        }
        Ok(settings)
    }
}
impl Preferences {
    pub fn indentation(&self, id: &str) -> Indentation {
        self.language_indents
            .get(Language::from_id(id))
            .unwrap_or(Indentation {
                width: self.indent,
                tabs: self.hard_tabs,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_follow_language_names_and_fit_the_profile() {
        let mut p:Preferences=serde_json::from_str(r#"{"new_language":"rust","language_indents":{"python":{"width":4,"tabs":false},"rust":{"width":2,"tabs":true}}}"#).unwrap();
        assert_eq!(p.new_language.id(), "rust");
        assert_eq!(
            p.indentation("rust"),
            Indentation {
                width: 2,
                tabs: true
            }
        );
        p.indent = 8;
        assert_eq!(p.indentation("python").width, 4);
        assert_eq!(p.indentation("udl:Custom").width, 8);
        p.language_indents.set(p.new_language, None);
        assert_eq!(p.indentation("rust").width, 8);
        assert_eq!(Language::default().id(), "auto");
        for name in IDS {
            p.language_indents.set(
                Language::from_id(name),
                Some(Indentation {
                    width: 16,
                    tabs: false,
                }),
            );
        }
        let bytes = serde_json::to_vec(&p).unwrap();
        assert!(
            bytes.len() as u64 <= super::super::MAX_BYTES,
            "{}",
            bytes.len()
        );
        assert_eq!(serde_json::from_slice::<Preferences>(&bytes).unwrap(), p);
    }
}
