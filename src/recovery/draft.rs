//! Drafts go to disk and come back piece by piece, so a large unsaved document
//! needs no second copy for a checkpoint or for the next launch.
use serde::de::{Deserialize, Deserializer, Error};
use serde::{Serialize, Serializer};
use serde_json::value::RawValue;
use std::fmt::Display;

const PIECE: usize = 64 * 1024;

/// A draft on its way to disk.
pub(super) struct Streamed<T>(pub T);

impl<T: Display> Serialize for Streamed<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

/// Read a string of a recovery file and hand it over in pieces. The session is
/// parsed from memory, so its text can be borrowed until it is unescaped.
pub fn read<'de, D: Deserializer<'de>>(source: D, push: impl FnMut(&str)) -> Result<(), D::Error> {
    let raw = <&RawValue>::deserialize(source)?.get();
    raw.strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .and_then(|text| unescape(text, push))
        .ok_or_else(|| D::Error::custom("Invalid draft text"))
}

fn unescape(mut rest: &str, mut push: impl FnMut(&str)) -> Option<()> {
    let mut piece = String::with_capacity(PIECE.min(rest.len()));
    while !rest.is_empty() {
        let plain = memchr::memchr(b'\\', rest.as_bytes()).unwrap_or(rest.len());
        let (plain, escape) = rest.split_at(plain);
        if piece.len() + plain.len() > PIECE {
            push(&piece);
            piece.clear();
        }
        if plain.len() > PIECE {
            push(plain);
        } else {
            piece.push_str(plain);
        }
        rest = escape;
        if !rest.is_empty() {
            let (character, len) = escaped(rest)?;
            piece.push(character);
            rest = &rest[len..];
        }
    }
    push(&piece);
    Some(())
}

/// The character that `text` starts with in escaped form, and the length of that.
fn escaped(text: &str) -> Option<(char, usize)> {
    let character = match text.as_bytes().get(1)? {
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        b'"' => '"',
        b'\\' => '\\',
        b'/' => '/',
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'u' => {
            let unit = |at: usize| u16::from_str_radix(text.get(at..at + 4)?, 16).ok();
            let first = unit(2)?;
            if let Some(character) = char::from_u32(first.into()) {
                return Some((character, 6));
            }
            let second = text[6..].starts_with("\\u").then(|| unit(8))??;
            let character = char::decode_utf16([first, second]).next()?.ok()?;
            return Some((character, 12));
        }
        _ => return None,
    };
    Some((character, 2))
}

#[cfg(test)]
mod tests {
    use super::{Deserialize, Deserializer, PIECE};

    #[derive(Debug, PartialEq)]
    struct Text(String);

    impl<'de> Deserialize<'de> for Text {
        fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
            let mut text = String::new();
            super::read(source, |piece| {
                assert!(piece.len() <= PIECE + 4 || !piece.contains(['\n', '"', '\\']));
                text.push_str(piece)
            })?;
            Ok(Self(text))
        }
    }

    #[test]
    fn pieces_read_the_same_text_as_a_whole_string() {
        let same = |json: &str| {
            let whole = serde_json::from_str::<Option<String>>(json);
            let pieces = serde_json::from_str::<Option<Text>>(json);
            assert_eq!(pieces.is_ok(), whole.is_ok(), "{json}");
            if let (Ok(pieces), Ok(whole)) = (pieces, whole) {
                assert_eq!(pieces.map(|text| text.0), whole, "{json}");
            }
        };
        // Characters, escapes, half of a pair, invalid escapes and unescaped characters.
        let parts: Vec<_> = r#"a é 👩 \n \r \t \b \f \/ \\ \" \u0000 \u001B \u00e9 \ud83d\ude00
            \uD83D \ude00 \u12 \u+123 \x \ ""#
            .split_whitespace()
            .chain(["\u{2028}", "\n"])
            .collect();
        for first in &parts {
            for second in &parts {
                same(&format!("\"{first}{second}\""));
                same(&format!("\"{second}abc{first}\""));
            }
        }
        for json in ["null", "\"\"", "\"", "1", "{}", "[\"a\"]", ""] {
            same(json);
        }
        // Escapes on both sides of the end of a piece, and long text without any.
        for len in [PIECE - 7, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE] {
            let long = "x".repeat(len);
            same(&format!(r#""{long}\ud83d\ude00\n{long}é\\{long}""#));
        }
        same(&serde_json::to_string(&"0123456789\r\n\t\"é".repeat(3 * PIECE / 10)).unwrap());
    }
}
