//! Decode source bytes only. No HTML rendering, RTF interpretation or URL loads.
use super::{CODE_PAGES, Encoding};
use crate::files;
use regex::bytes::Regex;
use std::sync::LazyLock;

fn decode(data: &[u8], encoding: Encoding) -> Option<String> {
    files::decode(data, encoding.label())
        .ok()
        .map(|(text, _)| text)
}

fn unicode_bom(data: &[u8]) -> bool {
    data.starts_with(b"\xef\xbb\xbf")
        || data.starts_with(b"\xff\xfe")
        || data.starts_with(b"\xfe\xff")
}

/// Keep the HTML markup and honor a charset declaration in the first 4 KiB.
pub fn html(data: &[u8]) -> Option<String> {
    if unicode_bom(data) {
        return decode(data, Encoding::Utf8);
    }
    static CHARSET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i-u)<meta\s+(?:[^>]*?[\s;])?charset\s*=\s*['"]?([a-z0-9._-]+)"#).unwrap()
    });
    let Some(captures) = CHARSET.captures(&data[..data.len().min(4096)]) else {
        return decode(data, Encoding::Utf8);
    };
    let label = std::str::from_utf8(&captures[1]).ok()?;
    if let Some(codec) = Encoding::ALL
        .iter()
        .find(|c| c.label().eq_ignore_ascii_case(label))
    {
        return decode(data, *codec);
    }
    let text = encoding_rs::Encoding::for_label(label.as_bytes())?
        .decode_without_bom_handling_and_without_replacement(data)?;
    (!text.contains('\0')).then(|| text.into_owned())
}

/// Preserve RTF control words and hex escapes verbatim. Read the ANSI code
/// page only from the header, before nested groups and document text.
pub fn rtf(data: &[u8]) -> Option<String> {
    if unicode_bom(data) || !data.starts_with(br"{\rtf") {
        return decode(data, Encoding::Utf8);
    }
    static PAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?-u)\\ansicpg([0-9]+)\b").unwrap());
    let prefix = &data[1..data.len().min(1024)];
    let header = prefix.split(|b| matches!(b, b'{' | b'}' | b' ')).next()?;
    if let Some(captures) = PAGE.captures(header) {
        let code = std::str::from_utf8(&captures[1])
            .ok()?
            .parse::<i32>()
            .ok()?;
        if code == 936 {
            let text =
                encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(data)?;
            return (!text.contains('\0')).then(|| text.into_owned());
        }
        let (_, codec) = CODE_PAGES.iter().find(|(page, _)| *page == code)?;
        return decode(data, *codec);
    }
    decode(data, Encoding::Utf8).or_else(|| {
        if header.windows(5).any(|s| s == br"\ansi") {
            decode(data, Encoding::Western)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn html_charset_and_bom_are_respected_without_rendering() {
        for (markup, encoding) in [
            ("<META charset = 'windows-1254'><b>İğüş</b>", "Windows-1254"),
            (
                "<meta http-equiv=\"Content-Type\" content=\"text/html;charset=iso-8859-1\">café",
                "ISO-8859-1",
            ),
            ("<meta charset=GB2312>・中文", "GB2312"),
            ("<meta charset=windows-1252>東京🦀", "UTF-16 BE"),
            ("<p>İzmir</p>", "UTF-16 LE"),
            ("<p>İzmir</p>", "UTF-8 BOM"),
        ] {
            assert_eq!(
                html(&files::encode(markup, encoding).unwrap()).as_deref(),
                Some(markup)
            );
        }
        let unrelated = "<meta data-charset=windows-1252>東京";
        assert_eq!(html(unrelated.as_bytes()).as_deref(), Some(unrelated));
        assert!(html(b"<meta charset=bogus>\xff").is_none());
        assert!(html(b"<meta charset=UTF-8>\xff").is_none());
        assert!(html(b"\xff\xfe\x00").is_none());
        assert!(html(b"<p>\0</p>").is_none());
    }

    #[test]
    fn rtf_preserves_control_words_and_uses_header_code_page() {
        for (rtf_source, encoding) in [
            (r"{\rtf1\ansi\ansicpg1254\deff0 İğüş\'fd}", "Windows-1254"),
            (r"{\rtf1\ansi\ansicpg1251 Привет}", "Windows-1251"),
            (r"{\rtf1\ansi café}", "Windows-1252"),
            (r"{\rtf1\ansi\ansicpg936 中文}", "GB2312"),
            (r"{\rtf1\ansi{\fonttbl\f0 Menlo;} 🦀}", "UTF-16 LE"),
        ] {
            assert_eq!(
                rtf(&files::encode(rtf_source, encoding).unwrap()).as_deref(),
                Some(rtf_source)
            );
        }
        assert!(rtf(br"{\rtf1\ansi\ansicpg99999 hello}").is_none());
        assert!(rtf(b"{\\rtf1\\ansi\\ansicpg65001 \xff}").is_none());
        assert!(rtf(b"{\\rtf1\\ansi \x00}").is_none());
    }
}
