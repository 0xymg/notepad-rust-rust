//! Import the common subset of Notepad++ lexer styles. A Lexilla lexer can
//! have finer categories than our engines, so the first matching style wins.
use super::{
    languages,
    styles::{Palette, TokenStyle, parse_color},
};
use roxmltree::Node;
use std::{io::Read, path::Path};

const INVALID: &str = "Invalid or unsupported style theme.";
const TOO_BIG: &str = "Choose a theme XML file up to 2 MiB.";

pub(super) fn read(path: &Path) -> Result<(Palette, Vec<String>), &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    const MAX: u64 = 2 * 1024 * 1024;
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| INVALID)?;
    if !file.metadata().map_err(|_| INVALID)?.is_file() {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    file.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > MAX {
        return Err(TOO_BIG);
    }
    let xml = if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        if !bytes.len().is_multiple_of(2) {
            return Err(INVALID);
        }
        let le = bytes[0] == 255;
        let words = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                if le {
                    u16::from_le_bytes([p[0], p[1]])
                } else {
                    u16::from_be_bytes([p[0], p[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&words).map_err(|_| INVALID)?
    } else {
        String::from_utf8(bytes).map_err(|_| INVALID)?
    };
    report(&xml)
}

fn language(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_ascii_lowercase();
    let key = match key.as_str() {
        "js" | "javascript.js" | "javascript.js.embedded" => "javascript",
        "cs" => "csharp",
        "fortran" => "f90",
        "fortran77" => "f77",
        "fcst" => "stx",
        "makefile" => "make",
        "props" => "properties",
        "shell" | "sh" => "bash",
        "caml" => "ocaml",
        "objective-c" => "objc",
        "typescript.ts" => "typescript",
        "normal text" => "text",
        s => s,
    };
    languages::MODES[1..]
        .iter()
        .find(|mode| mode.id == key || mode.label.eq_ignore_ascii_case(key))
        .map(|mode| mode.id)
}

fn token(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_ascii_uppercase();
    let key = key.as_str();
    Some(
        if matches!(key, "DEFAULT" | "DEFAULT STYLE" | "GLOBAL OVERRIDE") {
            ""
        } else if key.contains("COMMENT") {
            "comment"
        } else if key.contains("STRING")
            || key.contains("CHARACTER")
            || key.contains("QUOT")
            || key.starts_with("TRIPLE")
            || key.starts_with("F TRIPLE")
            || key.starts_with("TEMPLATE LIT.")
            || key == "VERBATIM"
        {
            "string"
        } else if key.contains("NUMBER") || key.contains("NUMERIC") {
            "number"
        } else if key.contains("OPERATOR") {
            "operator"
        } else if key.contains("PREPROCESSOR") || key.contains("DIRECTIVE") {
            "preproc"
        } else if key.contains("TYPE") || key.contains("CLASS") {
            "type"
        } else if key.contains("KEYWORD")
            || key.contains("INSTRUCTION")
            || key == "WORD"
            || key == "RESERVED"
        {
            "keyword"
        } else if key.contains("FUNCTION") || key.contains("METHOD") || key.contains("DEF NAME") {
            "function"
        } else if key.contains("ATTRIBUTE") || key == "DECORATOR" {
            "attribute"
        } else if key.contains("TAG") {
            "tag"
        } else if key.contains("CONSTANT") || key == "BOOLEAN" {
            "constant"
        } else if key.contains("VARIABLE")
            || key.contains("IDENTIFIER")
            || matches!(key, "SCALAR" | "PARAM")
        {
            "variable"
        } else if key.contains("LABEL") {
            "label"
        } else if key.contains("PROPERTY") || key == "KEY" {
            "property"
        } else if key.contains("REGEX") {
            "regex"
        } else if key.contains("TITLE") || key.contains("HEADER") {
            "title"
        } else {
            return None;
        },
    )
}

fn value(node: Node<'_, '_>) -> Result<TokenStyle, &'static str> {
    let flags = |attr: &str, max: u8| match node.attribute(attr) {
        None | Some("" | "-1") => Ok(None),
        Some(s) => s
            .parse::<u8>()
            .ok()
            .filter(|v| *v <= max)
            .map(Some)
            .ok_or(INVALID),
    };
    let mask = flags("colorStyle", 3)?.unwrap_or(3);
    let color = |attr: &str, bit: u8| match node.attribute(attr) {
        Some(s) if (mask & bit) != 0 && !matches!(s, "-1" | "FFFFFFFF" | "ffffffff") => {
            parse_color(s).map_err(|_| INVALID)
        }
        _ => Ok(None),
    };
    Ok(TokenStyle {
        foreground: color("fgColor", 1)?,
        background: color("bgColor", 2)?,
        // The bundled Monokai theme uses 10 on some styles. Keep the
        // bold, italic, underline and strike bits and ignore other flags.
        font: flags("fontStyle", u8::MAX)?.map(|bits| bits & 15),
    })
}

#[cfg(test)]
fn parse(xml: &str) -> Result<Palette, &'static str> {
    report(xml).map(|p| p.0)
}
fn report(xml: &str) -> Result<(Palette, Vec<String>), &'static str> {
    let mut skipped = std::collections::BTreeSet::new();
    let doc = roxmltree::Document::parse_with_options(
        xml.trim_start_matches('\u{feff}'),
        roxmltree::ParsingOptions {
            nodes_limit: 40000,
            ..Default::default()
        },
    )
    .map_err(|_| INVALID)?;
    let root = doc.root_element();
    if !root.has_tag_name("NotepadPlus") {
        return Err(INVALID);
    }
    // Standard themes place embedded JavaScript before the standalone lexer.
    // Read standalone entries first but retain embedded-only token families.
    let lexer = |node: Node<'_, '_>| {
        node.parent_element()
            .filter(|p| p.has_tag_name("LexerType"))
            .and_then(|p| p.attribute("name"))
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("javascript.js"))
    };
    let nodes = root.descendants().filter(Node::is_element);
    let primary = |node: &Node<'_, '_>| node.has_tag_name("WordsStyle") && lexer(*node);
    let mut out = Palette::default();
    for node in nodes
        .clone()
        .filter(primary)
        .chain(nodes.filter(|n| !primary(n)))
    {
        let name = node.attribute("name").unwrap_or("").trim();
        let (lang, class) =
            if node.has_tag_name("WidgetStyle") && name.eq_ignore_ascii_case("Default Style") {
                ("", "")
            } else if node.has_tag_name("WidgetStyle") {
                let Some(key) = super::styles::widget(name) else {
                    skipped.insert(format!("Widget · {name}"));
                    continue;
                };
                ("", key)
            } else if node.has_tag_name("WordsStyle") {
                let Some(parent) = node
                    .parent_element()
                    .filter(|p| p.has_tag_name("LexerType"))
                else {
                    continue;
                };
                let Some(id) = parent.attribute("name").and_then(language) else {
                    skipped.insert(format!(
                        "Lexer · {}",
                        parent.attribute("name").unwrap_or("?")
                    ));
                    continue;
                };
                let Some(class) = token(name) else {
                    skipped.insert(format!("{id} · {name}"));
                    continue;
                };
                (id, class)
            } else {
                continue;
            };
        for attr in ["fontName", "fontSize"] {
            if node
                .attribute(attr)
                .is_some_and(|v| !matches!(v, "" | "0" | "-1"))
            {
                skipped.insert(format!("{lang} {name} · {attr}"));
            }
        }
        if out.get(lang, class) == TokenStyle::default() {
            let mut style = value(node)?;
            if class.starts_with('@') {
                let mask = super::styles::channels(class);
                if mask & 1 == 0 && style.foreground.take().is_some() {
                    skipped.insert(format!("{name} · fgColor"));
                }
                if mask & 2 == 0 && style.background.take().is_some() {
                    skipped.insert(format!("{name} · bgColor"));
                }
                if style.font.take().is_some_and(|v| v != 0) {
                    skipped.insert(format!("{name} · fontStyle"));
                }
            }
            out.set(lang, class, style);
        } else {
            skipped.insert(format!("{lang} · {name} (merged)"));
        }
    }
    if out.is_empty() {
        Err(INVALID)
    } else {
        Ok((out, skipped.into_iter().collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widget_import_reports_unsupported_entries() {
        let (p,miss)=report(r#"<NotepadPlus><WidgetStyle name="Caret colour" fgColor="AA2200"/><WidgetStyle name="Unknown"/><WidgetStyle name="Line number margin" bgColor="00ABCD" fontSize="12"/></NotepadPlus>"#).unwrap();
        assert_eq!(p.get("", "@caret").foreground, Some(0xaa2200));
        assert_eq!(p.get("", "@margin").background, Some(0xabcd));
        assert_eq!(miss.len(), 2);
        if let Ok(dir) = std::env::var("NRR_REFERENCE") {
            let (p, miss) = read(&Path::new(&dir).join("stylers.xml")).unwrap();
            assert!(p.get("", "@caret").foreground.is_some());
            eprintln!("unmapped theme entries {}", miss.len());
        }
    }

    #[test]
    fn standalone_js_wins_per_token_and_embedded_only_styles_survive_restart() {
        let xml = r#"<NotepadPlus><LexerStyles>
            <LexerType name="javascript.js.embedded">
                <WordsStyle name="WORD" fgColor="FFFFFF"/>
                <WordsStyle name="TEMPLATE LIT. (CLIENT)" fgColor="AABBCC"/>
            </LexerType>
            <LexerType name="javascript">
                <WordsStyle name="COMMENT LINE" fgColor="334455"/>
            </LexerType>
            <LexerType name=" JavaScript.JS ">
                <WordsStyle name="INSTRUCTION WORD" fgColor="0000FF" fontStyle="3"/>
            </LexerType>
        </LexerStyles></NotepadPlus>"#;
        let (p, skipped) = report(xml).unwrap();
        assert_eq!(skipped, ["javascript · WORD (merged)"]);
        let restored: Palette = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(restored.get("javascript", "keyword").foreground, Some(0xff));
        assert_eq!(restored.get("javascript", "keyword").font, Some(3));
        assert_eq!(
            restored.get("javascript", "comment").foreground,
            Some(0x334455)
        );
        assert_eq!(
            restored.get("javascript", "string").foreground,
            Some(0xaabbcc)
        );
    }

    #[test]
    fn common_lexer_names_map_to_available_styles() {
        for name in ["TRIPLE DOUBLE", "F TRIPLEDOUBLE", "VERBATIM"] {
            assert_eq!(token(name), Some("string"));
        }
        assert_eq!(token("DECORATOR"), Some("attribute"));
        assert_eq!(token("SCALAR"), Some("variable"));
        assert_eq!(token("PARAM"), Some("variable"));
    }

    #[test]
    fn uses_standalone_javascript_and_resolves_lexer_aliases() {
        let xml = r#"<NotepadPlus><LexerStyles><LexerType name="javascript"><WordsStyle name="WORD" fgColor="FFFFFF"/></LexerType><LexerType name="javascript.js"><WordsStyle name="INSTRUCTION WORD" fgColor="0000FF"/></LexerType></LexerStyles></NotepadPlus>"#;
        assert_eq!(
            parse(xml).unwrap().get("javascript", "keyword").foreground,
            Some(0xff)
        );
        for id in [
            "fcST",
            "cs",
            "caml",
            "fortran",
            "fortran77",
            "props",
            "makefile",
        ] {
            assert!(language(id).is_some());
        }
    }

    #[test]
    fn imports_default_and_lexer_styles_preserving_font_bits_and_color_mask() {
        let xml = r#"<NotepadPlus><GlobalStyles><WidgetStyle name="Default Style" fgColor="FFFFFF" bgColor="102030"/></GlobalStyles><LexerStyles><LexerType name="js"><WordsStyle name="INSTRUCTION WORD" fgColor="0055CC" bgColor="000000" colorStyle="1" fontStyle="7"/><WordsStyle name="COMMENT LINE" fgColor="BBBBBB"/></LexerType></LexerStyles></NotepadPlus>"#;
        let result = parse(xml).unwrap();
        assert_eq!(
            result.effective("javascript", "keyword"),
            TokenStyle {
                foreground: Some(0x55cc),
                background: None,
                font: Some(7)
            }
        );
        assert_eq!(result.effective("rust", "").background, Some(0x102030));
        assert_eq!(
            result.effective("javascript", "comment").foreground,
            Some(0xbbbbbb)
        );
        assert!(parse(&xml.replace("0055CC", "red")).is_err());
        let monokai = xml.replace("fontStyle=\"7\"", "fontStyle=\"10\"");
        let style = parse(&monokai).unwrap().get("javascript", "keyword");
        assert_eq!(style.font, Some(10));
        assert_eq!(style.foreground, Some(0x55cc));
        assert!(parse(&xml.replace("fontStyle=\"7\"", "fontStyle=\"bad\"")).is_err());
        assert!(parse("<NotepadPlus/>").is_err());
        assert!(parse("<!DOCTYPE x><NotepadPlus/>").is_err());
    }
}
