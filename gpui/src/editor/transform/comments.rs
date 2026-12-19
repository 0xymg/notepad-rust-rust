use super::{Op, Op::*, Range, Rope};
use crate::editor::{UserLanguage, udl};

#[derive(Default)]
pub(super) struct Markers {
    pub line: Option<String>,
    pub block: Option<(String, String)>,
}

pub(super) fn markers(language: &str, definitions: &[UserLanguage]) -> Markers {
    if let Some(def) = udl::find(definitions, language) {
        return Markers {
            line: (!def.line_comment.is_empty()).then(|| def.line_comment.clone()),
            block: (!def.block_start.is_empty() && !def.block_end.is_empty())
                .then(|| (def.block_start.clone(), def.block_end.clone())),
        };
    }
    let c = Some(("/*", "*/"));
    let html = Some(("<!--", "-->"));
    let ml = Some(("(*", "*)"));
    let (line, block) = match language {
        "actionscript" | "c" | "csharp" | "cpp" | "d" | "dart" | "glsl" | "go" | "groovy"
        | "java" | "javascript" | "json5" | "jsonnet" | "kotlin" | "less" | "objc" | "prisma"
        | "qml" | "rust" | "scala" | "scss" | "solidity" | "swift" | "systemverilog" | "tsx"
        | "typescript" | "verilog" | "wgsl" | "php" | "proto" => (Some("//"), c),
        "zig" => (Some("//"), None),
        "dot" | "hcl" => (Some("#"), c),
        "ada" | "cabal" => (Some("--"), None),
        "haskell" | "elm" | "lean" | "purescript" => (Some("--"), Some(("{-", "-}"))),
        "lua" => (Some("--"), Some(("--[[", "]]"))),
        "sql" | "mssql" | "asn1" => (Some("--"), c),
        "avs" => (Some("#"), c),
        "baanc" => (Some("|"), None),
        "blitzbasic" | "purebasic" | "registry" | "kix" | "rebol" => (Some(";"), None),
        "csound" | "hollywood" => (Some(";"), c),
        "escript" | "oscript" | "rc" => (Some("//"), c),
        "gui4cli" => (Some("//"), None),
        "forth" => (Some("\\"), Some(("(", ")"))),
        "freebasic" => (Some("'"), Some(("/'", "'/"))),
        "nncrontab" => (Some("\\"), None),
        "mmixal" | "postscript" | "tex" | "txt2tags" => (Some("%"), None),
        "raku" => (Some("#"), Some(("#\x60{", "}"))),
        "sas" => (None, c),
        "scheme" => (Some(";"), Some(("#|", "|#"))),
        "smalltalk" => (None, Some(("\"", "\""))),
        "spice" => (Some("*"), None),
        "stx" => (Some("//"), ml),
        "visualprolog" => (Some("%"), c),
        "vhdl" => (Some("--"), c),
        "autoit" => (Some(";"), Some(("#cs\n", "\n#ce"))),
        "inno" => (Some(";"), None),
        "applescript" => (Some("--"), ml),
        "asm" | "clojure" | "ini" | "lisp" | "llvm" | "nsis" => (Some(";"), None),
        "racket" => (Some(";"), Some(("#|", "|#"))),
        "batch" => (Some("REM"), None),
        "bibtex" | "erlang" | "latex" => (Some("%"), None),
        "matlab" => (Some("%"), Some(("%{\n", "\n%}"))),
        "fortran" | "f77" | "f90" => (Some("!"), None),
        "vb" => (Some("'"), None),
        "viml" => (Some("\""), None),
        "pascal" => (Some("//"), ml),
        "f#" => (Some("//"), ml),
        "ocaml" | "sml" => (None, ml),
        "cfml" => (None, Some(("<!---", "--->"))),
        "asp" => (Some("'"), None),
        "ejs" => (None, Some(("<%#", "%>"))),
        "erb" => (None, html),
        "jinja2" | "twig" => (None, Some(("{#", "#}"))),
        "jsp" => (None, Some(("<%--", "--%>"))),
        "astro" | "html" | "markdown" | "mediawiki" | "svelte" | "vue" | "xml" => (None, html),
        "css" => (None, c),
        "powershell" => (Some("#"), Some(("<#", "#>"))),
        "julia" => (Some("#"), Some(("#=", "=#"))),
        "cmake" => (Some("#"), Some(("#[[", "]]"))),
        "nix" => (Some("#"), c),
        "coffeescript" => (Some("#"), Some(("###", "###"))),
        "adoc" => (Some("//"), Some(("////\n", "\n////"))),
        "haml" | "slim" => (Some("-#"), None),
        "rst" => (Some(".."), None),
        "bash" | "awk" | "crontab" | "crystal" | "dockerfile" | "dotenv" | "elixir" | "fish"
        | "gdscript" | "gitattributes" | "gitconfig" | "gitignore" | "gnuplot" | "graphql"
        | "htaccess" | "http" | "jq" | "livescript" | "make" | "nginx" | "nim" | "ninja"
        | "orgmode" | "perl" | "pip" | "properties" | "puppet" | "python" | "r" | "rego"
        | "robot" | "ruby" | "tcl" | "textproto" | "toml" | "vyper" | "yaml" => (Some("#"), None),
        "sass" | "stylus" => (Some("//"), c),
        _ => (None, None),
    };
    Markers {
        line: line.map(str::to_owned),
        block: block.map(|(a, b)| (a.to_owned(), b.to_owned())),
    }
}

fn indent(body: &str) -> usize {
    body.len() - body.trim_start_matches([' ', '\t']).len()
}

fn uncomment<'a>(body: &'a str, marker: &str) -> Option<&'a str> {
    let prefix = body.get(..marker.len())?;
    let suffix = &body[marker.len()..];
    if marker == "REM" {
        if !prefix.eq_ignore_ascii_case(marker) || suffix.starts_with(|c: char| !c.is_whitespace())
        {
            return None;
        }
    } else if prefix != marker {
        return None;
    }
    Some(suffix.strip_prefix(' ').unwrap_or(suffix))
}

pub(super) fn lines(body: &str, marker: &str, op: Op) -> String {
    let mut meaningful = body.lines().filter(|row| !row.trim().is_empty()).peekable();
    let remove = op == RemoveLineComment
        || (op == ToggleLineComment
            && meaningful.peek().is_some()
            && meaningful.all(|row| uncomment(&row[indent(row)..], marker).is_some()));
    let mut out = String::with_capacity(body.len());
    for row in body.split_inclusive('\n') {
        if row.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
            out.push_str(row);
            continue;
        }
        let at = indent(row);
        let content = &row[at..];
        out.push_str(&row[..at]);
        if remove {
            out.push_str(uncomment(content, marker).unwrap_or(content));
        } else {
            out.push_str(marker);
            out.push(' ');
            out.push_str(content);
        }
    }
    out
}

pub(super) fn block(
    text: &Rope,
    range: Range<usize>,
    body: &str,
    open: &str,
    close: &str,
    op: Op,
) -> Option<(Range<usize>, String)> {
    if op != AddBlockComment
        && let Some(inner) = body.strip_prefix(open).and_then(|s| s.strip_suffix(close))
    {
        return Some((range, inner.to_owned()));
    }
    if op != AddBlockComment
        && let Some(start) = range.start.checked_sub(open.len())
        && let Some(end) = range
            .end
            .checked_add(close.len())
            .filter(|&end| end <= text.len())
        && text.is_char_boundary(start)
        && text.is_char_boundary(end)
        && text.slice(start..range.start) == open
        && text.slice(range.end..end) == close
    {
        return Some((start..end, body.to_owned()));
    }
    if op == RemoveBlockComment || body.contains(close) {
        return None;
    }
    Some((range, format!("{open}{body}{close}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_comments_round_trip_indentation_and_endings() {
        let source = "\tlet 🦀 = 1;\r\n\n  next()\n";
        let added = lines(source, "//", ToggleLineComment);
        assert_eq!(added, "\t// let 🦀 = 1;\r\n\n  // next()\n");
        assert_eq!(lines(&added, "//", ToggleLineComment), source);
        assert_eq!(
            lines("rem test\r\nremember", "REM", RemoveLineComment),
            "test\r\nremember"
        );
    }

    #[test]
    fn block_removal_accepts_selected_inner_text() {
        let text = Rope::from("left<!--🦀-->right");
        let patch = block(&text, 8..12, "🦀", "<!--", "-->", RemoveBlockComment);
        assert_eq!(patch, Some((4..15, "🦀".to_owned())));
    }
}
