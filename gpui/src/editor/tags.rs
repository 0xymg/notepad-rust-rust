//! Caret-local HTML/XML tag matching. All ranges refer to the unchanged UTF-8
//! editor buffer. Skip declarations and raw text without evaluating any markup.
use std::ops::Range;

const MAX_DEPTH: usize = 4096;
const MAX_ATTRIBUTES: usize = 256;
const MAX_SPAN: usize = 4096;
const ATTRIBUTE_BUDGET: usize = 64 * 1024 - 2 * MAX_SPAN - 2;

#[derive(Clone, Copy)]
struct Tag<'a> {
    start: usize,
    end: usize,
    name: &'a str,
    closing: bool,
    standalone: bool,
    tail_start: usize,
}

impl Tag<'_> {
    fn active(self, text: &str, caret: usize) -> bool {
        (self.start..self.end).contains(&caret)
            || (self.end == caret && text.as_bytes().get(caret) != Some(&b'<'))
    }

    fn highlights(
        self,
        text: &str,
        html: bool,
        attrs: bool,
        close: Option<Tag<'_>>,
    ) -> Vec<Range<usize>> {
        if self.name.len() + 1 > MAX_SPAN || close.is_some_and(|tag| tag.end - tag.start > MAX_SPAN)
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        out.push(self.start..self.start + 1 + self.name.len());
        // Parse attribute spans only for the matched opener. Most tags visited
        // while walking to the caret require no allocations.
        if attrs {
            let mut budget = ATTRIBUTE_BUDGET;
            let _ = parse(text, self.start, html, |range| {
                if out.len() <= MAX_ATTRIBUTES && range.len() <= MAX_SPAN && range.len() <= budget {
                    budget -= range.len();
                    out.push(range);
                }
            });
        }
        out.push(self.tail_start..self.end);
        if let Some(tag) = close {
            out.push(tag.start..tag.end);
        }
        out
    }
}

fn one_of(name: &str, names: &[&str]) -> bool {
    names.iter().any(|other| name.eq_ignore_ascii_case(other))
}

fn void(name: &str) -> bool {
    one_of(
        name,
        &[
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ],
    )
}

fn raw_text(name: &str) -> bool {
    one_of(
        name,
        &[
            "script", "style", "title", "textarea", "iframe", "xmp", "noembed", "noframes",
        ],
    )
}

fn whitespace(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

// On malformed input resume at the next possible '<', never rescan a
// partially parsed prefix. A quoted value can contain '>' or markup-like text.
fn parse(
    text: &str,
    start: usize,
    html: bool,
    mut attribute: impl FnMut(Range<usize>),
) -> Result<Tag<'_>, usize> {
    let b = text.as_bytes();
    let closing = b.get(start + 1) == Some(&b'/');
    let first = start + 1 + usize::from(closing);
    let mut i = first;
    while let Some(&v) = b.get(i) {
        if v.is_ascii_alphabetic()
            || v >= 128
            || matches!(v, b'_' | b':')
            || (i > first && (v.is_ascii_digit() || matches!(v, b'-' | b'.')))
        {
            i += 1;
        } else {
            break;
        }
    }
    if i == first {
        return Err(i);
    }
    let name = &text[first..i];
    loop {
        let key = whitespace(b, i);
        let empty = !closing && b.get(key..key + 2) == Some(b"/>");
        if empty || b.get(key) == Some(&b'>') {
            return Ok(Tag {
                start,
                name,
                closing,
                end: key + 1 + usize::from(empty),
                standalone: empty || (html && !closing && void(name)),
                tail_start: key,
            });
        }
        if closing || key == i {
            return Err(key);
        }
        i = key;
        while let Some(&v) = b.get(i) {
            if v.is_ascii_whitespace() || matches!(v, b'=' | b'/' | b'>' | b'<' | b'\'' | b'"') {
                break;
            }
            i += 1;
        }
        if key == i {
            return Err(i);
        }
        let eq = whitespace(b, i);
        if b.get(eq) == Some(&b'=') {
            i = whitespace(b, eq + 1);
            match b.get(i).copied() {
                Some(quote @ (b'"' | b'\'')) => {
                    i += 1;
                    i += text[i..].find(quote as char).ok_or(text.len())? + 1;
                }
                Some(_) if html => {
                    let value = i;
                    while let Some(&v) = b.get(i) {
                        if v.is_ascii_whitespace()
                            || matches!(v, b'<' | b'>' | b'\'' | b'"' | b'`' | b'=')
                        {
                            break;
                        }
                        i += 1;
                    }
                    if value == i {
                        return Err(i);
                    }
                }
                _ => return Err(i),
            }
        } else if !html {
            return Err(eq);
        }
        attribute(key..i);
    }
}

// A DOCTYPE internal subset can contain declarations and quoted brackets.
fn declaration(s: &str) -> usize {
    for (prefix, terminator) in [
        ("<!--", "-->"),
        ("<![CDATA[", "]]>"),
        ("<?", "?>"),
        ("<%", "%>"),
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest
                .find(terminator)
                .map_or(s.len(), |i| prefix.len() + i + terminator.len());
        }
    }
    let mut quote = None;
    let mut depth = 0usize;
    for (i, b) in s.bytes().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'[' => depth += 1,
                b']' => depth = depth.saturating_sub(1),
                b'>' if depth == 0 => return i + 1,
                _ => {}
            }
        }
    }
    s.len()
}

fn raw_close(s: &str, name: &str) -> Option<usize> {
    s.match_indices("</").find_map(|(i, _)| {
        let end = i + 2 + name.len();
        (s.get(i + 2..end)?.eq_ignore_ascii_case(name)
            && s.as_bytes().get(whitespace(s.as_bytes(), end)) == Some(&b'>'))
        .then_some(i)
    })
}

/// Return the tag completed by typing the last '>' in a bounded window.
/// Reuse the matching scanner's declaration and raw-text exclusions.
pub(super) fn completed_tag(text: &str, html: bool) -> Option<&str> {
    let mut pos = 0;
    while let Some(delta) = text[pos..].find('<') {
        let at = pos + delta;
        if matches!(text.as_bytes().get(at + 1), Some(b'!' | b'?' | b'%')) {
            pos = at + declaration(&text[at..]);
            continue;
        }
        let tag = match parse(text, at, html, |_| {}) {
            Ok(tag) => tag,
            Err(next) => {
                pos = next;
                continue;
            }
        };
        pos = tag.end;
        if tag.standalone || tag.closing {
            continue;
        }
        if pos == text.len() {
            return (tag.name.len() <= 256).then_some(tag.name);
        }
        if html && raw_text(tag.name) {
            pos += raw_close(&text[pos..], tag.name)?;
        }
    }
    None
}

/// Match only a tag touching the caret, never an arbitrary enclosing pair.
pub(super) fn matching(
    text: &str,
    caret: usize,
    html: bool,
    attributes: bool,
) -> Vec<Range<usize>> {
    if !text.is_char_boundary(caret) {
        return Vec::new();
    }
    let mut stack: Vec<Tag<'_>> = Vec::new();
    let mut pos = 0;
    let mut awaiting = false;
    while let Some(delta) = text[pos..].find('<') {
        let at = pos + delta;
        if at > caret && !awaiting {
            break;
        }
        if matches!(text.as_bytes().get(at + 1), Some(b'!' | b'?' | b'%')) {
            pos = at + declaration(&text[at..]);
            continue;
        }
        let tag = match parse(text, at, html, |_| {}) {
            Ok(tag) => tag,
            Err(next) => {
                pos = next;
                continue;
            }
        };
        pos = tag.end;
        let active = tag.active(text, caret);
        if tag.standalone {
            if active {
                return tag.highlights(text, html, attributes, None);
            }
        } else if tag.closing {
            while let Some(open) = stack.pop() {
                if open.name == tag.name || (html && open.name.eq_ignore_ascii_case(tag.name)) {
                    if active || open.active(text, caret) {
                        return open.highlights(text, html, attributes, Some(tag));
                    }
                    break;
                }
                // Omitted end tags are common in HTML lists and tables.
                if html
                    && one_of(
                        open.name,
                        &[
                            "li", "p", "dt", "dd", "option", "optgroup", "th", "td", "tr", "thead",
                            "tbody", "tfoot",
                        ],
                    )
                {
                    if open.active(text, caret) {
                        return Vec::new();
                    }
                    continue;
                }
                // Crossing pairs are ambiguous. Do not join unrelated regions.
                if awaiting || active {
                    return Vec::new();
                }
                stack.clear();
                break;
            }
        } else {
            if stack.len() >= MAX_DEPTH {
                return Vec::new();
            }
            stack.push(tag);
            awaiting |= active;
            if html && raw_text(tag.name) {
                let Some(next) = raw_close(&text[pos..], tag.name) else {
                    break;
                };
                pos += next;
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn highlighted(s: &str, pos: usize, html: bool, attrs: bool) -> Vec<&str> {
        let spans = matching(s, pos, html, attrs);
        assert!(spans.windows(2).all(|p| p[0].end <= p[1].start));
        spans.into_iter().map(|r| &s[r]).collect()
    }

    #[test]
    fn pairs_nested_names_from_either_side_in_utf8() {
        let s = "🦀<ns:ö id='üst'><ns:ö x = \"a > b\">中</ns:ö></ns:ö>";
        let inner = ["<ns:ö", "x = \"a > b\"", ">", "</ns:ö>"];
        for i in [
            s.find("x =").unwrap(),
            s.find("> b").unwrap(),
            s.find("</").unwrap(),
        ] {
            assert_eq!(highlighted(s, i, false, true), inner);
        }
        for i in [s.find('<').unwrap(), s.len()] {
            assert_eq!(
                highlighted(s, i, false, true),
                ["<ns:ö", "id='üst'", ">", "</ns:ö>"]
            );
            assert_eq!(highlighted(s, i, false, false), ["<ns:ö", ">", "</ns:ö>"]);
        }
        assert!(matching(s, 1, false, true).is_empty());
        assert!(matching(s, s.len() + 1, false, true).is_empty());
    }

    #[test]
    fn html_is_case_insensitive_and_handles_void_attributes_and_adjacent_tags() {
        let s = "<DIV><Input disabled value=test class='🦀'><img src=https://host/></div>";
        assert_eq!(highlighted(s, 1, true, true), ["<DIV", ">", "</div>"]);
        assert!(matching("<DIV></div>", 1, false, true).is_empty());
        assert_eq!(
            highlighted(s, 5, true, true),
            ["<Input", "disabled", "value=test", "class='🦀'", ">"]
        );
        assert_eq!(
            highlighted(s, s.find("host").unwrap(), true, true),
            ["<img", "src=https://host/", ">"]
        );
        assert_eq!(
            highlighted("<img></img>", 1, false, true),
            ["<img", ">", "</img>"]
        );
        assert_eq!(highlighted("<img/>", 1, false, true), ["<img", "/>"]);
        assert_eq!(
            highlighted("<ul><li>a<li>b</ul>", 1, true, true),
            ["<ul", ">", "</ul>"]
        );
    }

    #[test]
    fn skips_comments_cdata_processing_instructions_and_internal_subset() {
        let s = r#"<?xml version="1.0"?><!DOCTYPE a [<!ENTITY x "<a/>">]><a><!-- </a> --><![CDATA[<fake/>]]><?x <a/>?></a>"#;
        for pos in [
            s.find("<a/>"),
            s.find("</a>"),
            s.find("fake"),
            s.rfind("<a/>"),
        ] {
            assert!(matching(s, pos.unwrap() + 1, false, true).is_empty());
        }
        let spans = matching(s, s.find("<a>").unwrap(), false, true);
        assert_eq!(spans.last().unwrap().start, s.rfind("</a>").unwrap());
    }

    #[test]
    fn html_raw_text_is_opaque_until_the_exact_closing_name() {
        for name in ["script", "style", "textarea", "title"] {
            let s = format!(
                r#"<main><{name}>if (a < b) "<fake/> </{name}x> </main>"</{} ></main>"#,
                name.to_uppercase()
            );
            assert!(matching(&s, s.find("fake").unwrap(), true, true).is_empty());
            assert_eq!(highlighted(&s, 2, true, true), ["<main", ">", "</main>"]);
            assert_eq!(matching(&s, 8, true, true).len(), 3);
        }
    }

    #[test]
    fn partial_input_crossings_and_large_documents_are_bounded() {
        for s in [
            "",
            "<",
            "<a",
            "<a>",
            "<a x=\"unfinished>",
            "<a><b></a></b>",
            "<a></ab>",
            "<a><!--</a>",
        ] {
            assert!(matching(s, 1, false, true).is_empty(), "{s}");
        }
        assert!(matching("<a>text</a>", 5, false, true).is_empty());
        let deep = format!(
            "{}{}",
            "<x>".repeat(MAX_DEPTH + 1),
            "</x>".repeat(MAX_DEPTH + 1)
        );
        assert!(matching(&deep, 0, true, true).is_empty());
        let many = format!("<x {} />", "a='1' ".repeat(512));
        assert_eq!(matching(&many, 0, false, true).len(), MAX_ATTRIBUTES + 2);
        let big = format!("<x a='{}' b='ok'/>", "🦀".repeat(MAX_SPAN));
        assert_eq!(highlighted(&big, 0, false, true), ["<x", "b='ok'", "/>"]);
    }
}
