use rspad::recovery::preferences::{UserLanguage, UserLanguageGrammar, UserTokenStyle};

pub(super) fn parse_bytes(bytes: &[u8]) -> Result<UserLanguage, String> {
    let (body, little_endian) = match bytes {
        [0xff, 0xfe, rest @ ..] => (rest, true),
        [0xfe, 0xff, rest @ ..] => (rest, false),
        _ => {
            let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
            return parse(std::str::from_utf8(body).map_err(|e| e.to_string())?);
        }
    };
    let (units, rest) = body.as_chunks::<2>();
    if !rest.is_empty() {
        return Err("The XML file contains incomplete UTF-16 text.".into());
    }
    let text: Result<String, _> = char::decode_utf16(units.iter().map(|unit| {
        let pair = [unit[0], unit[1]];
        if little_endian {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    }))
    .collect();
    parse(&text.map_err(|e| e.to_string())?)
}

pub(super) fn parse(xml: &str) -> Result<UserLanguage, String> {
    if xml.len() > 1024 * 1024 {
        return Err("Choose a UDL file under 1 MiB.".into());
    }
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Invalid XML · {e}"))?;
    let mut languages = doc.descendants().filter(|n| n.has_tag_name("UserLang"));
    let root = languages.next().ok_or("Missing UserLang element.")?;
    if languages.next().is_some() {
        return Err("Import one UserLang definition per file.".into());
    }
    let mut def = UserLanguage {
        name: root.attribute("name").unwrap_or_default().into(),
        function_word: root.attribute("nrrFunction").unwrap_or_default().into(),
        extensions: root.attribute("ext").unwrap_or_default().into(),
        ..Default::default()
    };
    let mut grammar = UserLanguageGrammar::default();
    for node in root.descendants().filter(|node| node.is_element()) {
        match node.tag_name().name() {
            "Global" => {
                let yes = |name| {
                    node.attribute(name)
                        .is_some_and(|s| s.eq_ignore_ascii_case("yes"))
                };
                let code = |name| {
                    node.attribute(name)
                        .and_then(|s| s.parse().ok())
                        .unwrap_or_default()
                };
                def.ignore_case = yes("caseIgnored");
                grammar.fold_comments = yes("allowFoldOfComments");
                grammar.fold_compact = yes("foldCompact");
                grammar.pure_line_comment = code("forcePureLC");
                grammar.decimal_separator = code("decimalSeparator");
            }
            "Prefix" => {
                for attr in node.attributes() {
                    if let Some(i) = keyword_group(attr.name()) {
                        grammar.prefix[i] = attr.value().eq_ignore_ascii_case("yes");
                    }
                }
            }
            "Keywords" => {
                let name = node.attribute("name").unwrap_or_default();
                let value = node.text().unwrap_or_default();
                if let Some(i) = keyword_group(name) {
                    grammar.keywords[i] = words(value, true);
                } else {
                    match name {
                        "Comments" => {
                            numbered(value, &mut grammar.comments);
                        }
                        name if name.starts_with("Numbers, ") => {
                            if let Some(i) = [
                                "prefix1", "prefix2", "extras1", "extras2", "suffix1", "suffix2",
                                "range",
                            ]
                            .iter()
                            .position(|&s| s == &name["Numbers, ".len()..])
                            {
                                def.numbers.get_or_insert_default().lists[i] = words(value, false);
                            }
                        }
                        "Delimiters" => {
                            let mut groups: [Vec<String>; 24] = Default::default();
                            let alternatives = numbered(value, &mut groups);
                            for (i, pair) in grammar.paired_delimiters.iter_mut().enumerate() {
                                let start = i * 3;
                                *pair = !alternatives[start]
                                    && !alternatives[start + 2]
                                    && groups[start].len() > 1
                                    && groups[start].len() == groups[start + 2].len();
                            }
                            let mut groups = groups.into_iter();
                            grammar.delimiters = std::array::from_fn(|_| {
                                std::array::from_fn(|_| groups.next().unwrap())
                            });
                        }
                        "Operators1" | "Operators2" => {
                            let i = usize::from(name == "Operators2");
                            grammar.operators[i] = words(value, i == 1);
                        }
                        _ => {
                            if let Some((group, role)) = name.split_once(", ")
                                && let Some(i) =
                                    ["Folders in code1", "Folders in code2", "Folders in comment"]
                                        .iter()
                                        .position(|&s| s == group)
                                && let Some(j) =
                                    ["open", "middle", "close"].iter().position(|&s| s == role)
                            {
                                grammar.folders[i][j] = words(value, true);
                            }
                        }
                    }
                }
            }
            "WordsStyle" => {
                if let Some(name) = node.attribute("name") {
                    let color_mask = node
                        .attribute("colorStyle")
                        .and_then(|v| v.parse::<u8>().ok())
                        .unwrap_or(3);
                    let color = |attr| {
                        node.attribute(attr)
                            .and_then(|v| u32::from_str_radix(v, 16).ok())
                            .filter(|&v| v <= 0xffffff)
                    };
                    grammar.styles.insert(
                        name.to_ascii_uppercase(),
                        UserTokenStyle {
                            foreground: (color_mask & 1 != 0).then(|| color("fgColor")).flatten(),
                            background: (color_mask & 2 != 0).then(|| color("bgColor")).flatten(),
                            font: node.attribute("fontStyle").and_then(|v| v.parse().ok()),
                            nesting: node
                                .attribute("nesting")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or_default(),
                        },
                    );
                }
            }
            _ => {}
        }
    }
    let marker = |i: usize| {
        grammar.comments[i]
            .first()
            .filter(|s| s.as_str() != "\n" && !s.chars().any(char::is_whitespace))
            .cloned()
            .unwrap_or_default()
    };
    def.line_comment = marker(0);
    def.block_start = marker(3);
    def.block_end = marker(4);
    if def.block_start.is_empty() || def.block_end.is_empty() {
        def.block_start.clear();
        def.block_end.clear();
    }
    def.keywords = grammar
        .keywords
        .iter()
        .flatten()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(numbers) = &mut def.numbers {
        numbers.decimal_separator = grammar.decimal_separator;
    }
    def.grammar = Some(grammar);
    Ok(def)
}

fn keyword_group(name: &str) -> Option<usize> {
    let suffix = name
        .strip_prefix("Keywords")
        .or_else(|| name.strip_prefix("Words"))?;
    let value = suffix.parse::<usize>().ok()?;
    (1..=8).contains(&value).then(|| value - 1)
}

pub(super) fn words(mut value: &str, phrases: bool) -> Vec<String> {
    let mut out = Vec::new();
    while !value.trim_start().is_empty() {
        value = value.trim_start();
        if phrases
            && let Some(quote) = value.chars().next().filter(|c| matches!(c, '\'' | '"'))
            && let Some((word, rest)) = value[1..].split_once(quote)
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            if !word.trim().is_empty() {
                out.push(
                    word.split_whitespace()
                        .collect::<Vec<_>>()
                        .join(if quote == '"' { " " } else { "\t" }),
                );
            }
            value = rest;
            continue;
        }
        let count = value.find(char::is_whitespace).unwrap_or(value.len());
        out.push(value[..count].into());
        value = &value[count..];
    }
    out
}

// Marker indices are stored as two decimal digits. Parenthesized lists contain
// alternative tokens for the same marker, including the special EOL sentinel.
fn numbered<const N: usize>(mut value: &str, fields: &mut [Vec<String>; N]) -> [bool; N] {
    let mut alternatives = [false; N];
    while !value.trim_start().is_empty() {
        value = value.trim_start();
        let Some(index) = value.get(..2).and_then(|s| s.parse::<usize>().ok()) else {
            value = value
                .find(char::is_whitespace)
                .map_or("", |end| &value[end..]);
            continue;
        };
        value = &value[2..];
        let (tokens, rest) = if let Some(group) = value.strip_prefix("((")
            && let Some((tokens, rest)) = group.split_once("))")
        {
            if index < N {
                alternatives[index] = true;
            }
            (tokens, rest)
        } else {
            let end = value.find(char::is_whitespace).unwrap_or(value.len());
            (&value[..end], &value[end..])
        };
        if let Some(field) = fields.get_mut(index) {
            field.extend(tokens.split_whitespace().map(|token| {
                if token == "EOL" {
                    "\n".into()
                } else {
                    token.into()
                }
            }));
        }
        value = rest;
    }
    alternatives
}

pub(super) fn expand(d: &UserLanguage) -> UserLanguageGrammar {
    if let Some(g) = &d.grammar {
        return g.clone();
    }
    let mut g = UserLanguageGrammar {
        decimal_separator: d.decimal_separator(),
        ..Default::default()
    };
    g.keywords[0] = words(&d.keywords, true);
    for (i, s) in [(0, &d.line_comment), (3, &d.block_start), (4, &d.block_end)] {
        if !s.is_empty() {
            g.comments[i].push(s.clone())
        }
    }
    for (i, q) in ["\"", "'"].into_iter().enumerate() {
        g.delimiters[i] = [vec![q.into()], vec!["\\".into()], vec![q.into()]];
    }
    g
}

pub(super) fn list(v: &[String]) -> String {
    v.iter()
        .map(|s| {
            if s == "\n" {
                "EOL".into()
            } else if s.contains('\t') {
                format!("'{}'", s.replace('\t', " "))
            } else if s.contains(' ') {
                format!("\"{s}\"")
            } else {
                s.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn markers<'a>(
    fields: impl Iterator<Item = &'a Vec<String>>,
    paired: impl Fn(usize) -> bool,
) -> String {
    let mut parts = vec![];
    for (i, v) in fields.enumerate() {
        if v.len() > 1 && paired(i) {
            parts.extend(
                v.iter()
                    .map(|s| format!("{i:02}{}", list(std::slice::from_ref(s)))),
            );
        } else if v.len() > 1 || v.iter().any(|s| s == "\n") {
            parts.push(format!("{i:02}(({}))", list(v)));
        } else {
            parts.push(format!("{i:02}{}", list(v)))
        }
    }
    parts.join(" ")
}

pub(super) fn export(d: &UserLanguage) -> Result<String, String> {
    use std::fmt::Write;
    let esc = |v: &str| {
        v.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let yes = |v| if v { "yes" } else { "no" };
    let g = expand(d);
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<NotepadPlus><UserLang name="{}" ext="{}" udlVersion="2.1" nrrFunction="{}">
<Settings><Global caseIgnored="{}" allowFoldOfComments="{}" foldCompact="{}" forcePureLC="{}" decimalSeparator="{}"/>
<Prefix"#,
        esc(&d.name),
        esc(&d.extensions),
        esc(&d.function_word),
        yes(d.ignore_case),
        yes(g.fold_comments),
        yes(g.fold_compact),
        g.pure_line_comment,
        g.decimal_separator
    );
    for (i, v) in g.prefix.iter().enumerate() {
        write!(xml, " Keywords{}=\"{}\"", i + 1, yes(*v)).unwrap()
    }
    xml.push_str("/></Settings>\n<KeywordLists>\n");
    let mut add = |name: &str, value: String| {
        writeln!(xml, "<Keywords name=\"{name}\">{}</Keywords>", esc(&value)).unwrap()
    };
    add("Comments", markers(g.comments.iter(), |_| true));
    if let Some(numbers) = &d.numbers {
        for (k, v) in [
            "prefix1", "prefix2", "extras1", "extras2", "suffix1", "suffix2", "range",
        ]
        .iter()
        .zip(&numbers.lists)
        {
            add(&format!("Numbers, {k}"), list(v));
        }
    }
    for (i, v) in g.operators.iter().enumerate() {
        add(&format!("Operators{}", i + 1), list(v))
    }
    for (section, fields) in ["code1", "code2", "comment"].iter().zip(&g.folders) {
        for (role, v) in ["open", "middle", "close"].iter().zip(fields) {
            add(&format!("Folders in {section}, {role}"), list(v))
        }
    }
    for (i, v) in g.keywords.iter().enumerate() {
        add(&format!("Keywords{}", i + 1), list(v))
    }
    add(
        "Delimiters",
        markers(g.delimiters.iter().flatten(), |i| {
            g.paired_delimiters[i / 3]
        }),
    );
    xml.push_str("</KeywordLists>\n<Styles>\n");
    for (name, s) in &g.styles {
        let mask = u8::from(s.foreground.is_some()) + 2 * u8::from(s.background.is_some());
        write!(
            xml,
            "<WordsStyle name=\"{}\" colorStyle=\"{mask}\" nesting=\"{}\"",
            esc(name),
            s.nesting
        )
        .unwrap();
        for (attr, color) in [("fgColor", s.foreground), ("bgColor", s.background)] {
            if let Some(v) = color {
                write!(xml, " {attr}=\"{v:06X}\"").unwrap()
            }
        }
        if let Some(v) = s.font {
            write!(xml, " fontStyle=\"{v}\"").unwrap()
        }
        xml.push_str("/>\n");
    }
    xml.push_str("</Styles></UserLang></NotepadPlus>\n");
    let check = parse(&xml)?;
    if check.grammar.as_ref() != Some(&g)
        || d.numbers != check.numbers
        || check.name != d.name
        || check.extensions != d.extensions
        || check.function_word != d.function_word
        || check.ignore_case != d.ignore_case
    {
        return Err("Cannot export these tokens without changing their meaning.".into());
    }
    Ok(xml)
}

#[test]
fn round_trip_preserves_phrases_pairs_folds_and_styles() {
    let def=parse(r#"<UserLang name="A &amp; B" ext="ab" nrrFunction="def"><Global foldCompact="yes" allowFoldOfComments="yes"/><Prefix Keywords5="yes"/><Keywords name="Keywords5">'one two' "three four"</Keywords><Keywords name="Delimiters">00[ 00{ 02] 02} 03((z x)) 05((a b))</Keywords><Keywords name="Comments">00// 02((EOL))</Keywords><Keywords name="Numbers, suffix1">L</Keywords><Keywords name="Folders in code2, open">BEGIN</Keywords><WordsStyle name="DELIMITERS1" fgColor="CC4400" nesting="1024" fontStyle="3"/></UserLang>"#).unwrap();
    assert_eq!(parse(&export(&def).unwrap()).unwrap(), def);
}
