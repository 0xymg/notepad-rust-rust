//! Keep detection independent from grammar initialization and editor creation.
use std::path::Path;

pub(super) mod keywords;

pub const PLAIN: &str = "text";
pub const AUTO: &str = "auto";
pub const HEADER_LIMIT: usize = 256;

#[cfg(feature = "syntax")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Plain,
    Tree,
    Syntect,
    Lexical,
}

pub struct Mode {
    pub id: &'static str,
    pub label: &'static str,
    pub(super) extensions: &'static [&'static str],
    #[cfg(feature = "syntax")]
    pub engine: Engine,
}

macro_rules! modes {
    ($($engine:ident $id:literal => $label:literal [$($ext:literal),*]),* $(,)?) => {
        pub const MODES: &[Mode] = &[$(Mode {
            id: $id,
            label: $label,
            extensions: &[$($ext),*],
            #[cfg(feature = "syntax")]
            engine: Engine::$engine,
        }),*];
    };
}

// Explicit routing avoids grammar aliases (notably SCSS -> CSS) and keeps
// filename detection independent of the lazy syntax collection.
include!("../../../src/language_modes.rs");

pub fn mode(id: &str) -> Option<&'static Mode> {
    MODES.iter().find(|m| m.id == id)
}

/// Use the same alphabetic groups in the macOS and in-window menus.
pub fn groups() -> impl Iterator<Item = (&'static str, &'static [Mode])> {
    fn group(m: &Mode) -> &'static str {
        match m.label.as_bytes()[0].to_ascii_uppercase() {
            b'A' => "A",
            b'B' => "B",
            b'C' => "C",
            b'D'..=b'E' => "D – E",
            b'F' => "F",
            b'G' => "G",
            b'H' => "H",
            b'I'..=b'J' => "I – J",
            b'K'..=b'L' => "K – L",
            b'M' => "M",
            b'N'..=b'O' => "N – O",
            b'P' => "P",
            b'Q'..=b'R' => "Q – R",
            b'S' if m.label.as_bytes()[1].to_ascii_lowercase() < b'p' => "S – So",
            b'S' => "Sp – Sz",
            b'T' => "T",
            _ => "U – Z",
        }
    }
    MODES[2..]
        .chunk_by(|a, b| group(a) == group(b))
        .map(|items| (group(&items[0]), items))
}

pub fn choices(query: &str) -> Vec<&'static Mode> {
    let q = query.trim().trim_start_matches('.').to_ascii_lowercase();
    let detected = detect(Some(Path::new(query.trim())), "");
    let file = (detected != PLAIN).then_some(detected);
    let mut ranked = Vec::new();
    for m in MODES {
        let rank = if q.is_empty()
            || (query.trim().starts_with('.') && m.extensions.contains(&q.as_str()))
        {
            0
        } else if m.id == q || m.label.eq_ignore_ascii_case(&q) {
            1
        } else if file == Some(m.id) || m.extensions.contains(&q.as_str()) {
            2
        } else if m.label.to_ascii_lowercase().starts_with(&q) || m.id.starts_with(&q) {
            3
        } else if m.label.to_ascii_lowercase().contains(&q) || m.id.contains(&q) {
            4
        } else {
            continue;
        };
        ranked.push((rank, m));
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, m)| m).collect()
}

/// As much of a text as [`detect`] looks at.
pub fn header(text: &super::input::Rope) -> String {
    text.chars().take(HEADER_LIMIT + 1).collect()
}

fn script(header: &str) -> Option<&'static str> {
    // Ignore long headers instead of guessing an interpreter from a partial name.
    let prefix = &header[..header.floor_char_boundary(HEADER_LIMIT + 1)];
    let first = prefix.lines().next()?;
    if first.len() > HEADER_LIMIT || (prefix.len() < header.len() && !prefix.contains('\n')) {
        return None;
    }
    let line = first.trim_start_matches('\u{feff}').strip_prefix("#!")?;
    let mut parts = line.split_ascii_whitespace();
    let executable = parts.next()?.rsplit('/').next()?;
    let name = if executable == "env" {
        parts
            .find(|s| !s.starts_with('-') && !s.contains('='))?
            .rsplit('/')
            .next()?
    } else {
        executable
    };
    Some(match name {
        "bash" | "sh" | "dash" | "zsh" | "ash" => "bash",
        "awk" | "gawk" | "mawk" => "awk",
        "fish" => "fish",
        "julia" => "julia",
        "tclsh" | "wish" => "tcl",
        "groovy" => "groovy",
        "coffee" => "coffeescript",
        "racket" => "racket",
        "raku" | "perl6" => "raku",
        "guile" | "scheme" | "gosh" | "csi" => "scheme",
        "gforth" => "forth",
        "osascript" => "applescript",
        "jq" => "jq",
        "python" | "python2" | "python3" => "python",
        v if v
            .strip_prefix("python3.")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())) =>
        {
            "python"
        }
        "node" | "nodejs" | "bun" => "javascript",
        "deno" | "ts-node" => "typescript",
        "ruby" => "ruby",
        "perl" => "perl",
        "php" => "php",
        "pwsh" | "powershell" => "powershell",
        "elixir" => "elixir",
        "escript" => "erlang",
        "lua" | "lua5.1" | "lua5.2" | "lua5.3" | "lua5.4" | "luajit" => "lua",
        "Rscript" => "r",
        "runghc" | "runhaskell" => "haskell",
        "kotlin" => "kotlin",
        "scala" => "scala",
        "dart" => "dart",
        "clojure" | "bb" => "clojure",
        "swift" => "swift",
        _ => return None,
    })
}

pub(super) fn hex_record(line: &str) -> Option<&str> {
    let record = line.trim().strip_prefix(':')?;
    if record.len() < 10 || !record.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let count = usize::from_str_radix(&record[..2], 16).ok()?;
    (record.len() == 10 + count * 2
        && matches!(&record[6..8], "00" | "01" | "02" | "03" | "04" | "05"))
    .then_some(record)
}

pub fn detect(path: Option<&Path>, header: &str) -> &'static str {
    if let Some(path) = path {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "dockerfile" | "containerfile" => return "dockerfile",
            n if n.starts_with("dockerfile.") || n.starts_with("containerfile.") => {
                return "dockerfile";
            }
            ".env" => return "dotenv",
            n if n.starts_with(".env.") => return "dotenv",
            ".gitignore" | ".dockerignore" | ".npmignore" | ".ignore" => return "gitignore",
            "cmakelists.txt" => return "cmake",
            "makefile" | "gnumakefile" | "bsdmakefile" => return "make",
            "nginx.conf" | "mime.types" => return "nginx",
            ".gitconfig" | ".gitmodules" => return "gitconfig",
            ".gitattributes" => return "gitattributes",
            ".htaccess" | "httpd.conf" | "apache2.conf" => return "htaccess",
            ".vimrc" | ".gvimrc" | "_vimrc" | "_gvimrc" => return "viml",
            ".zshrc" | ".zshenv" | ".zprofile" | ".zlogin" | ".zlogout" => return "bash",
            "jenkinsfile" => return "groovy",
            "cakefile" => return "coffeescript",
            "crontab" => return "crontab",
            "requirements.txt" | "requirements.in" => return "pip",
            "pipfile.lock" => return "json",
            "makefile.am" | "makefile.in" => return "make",
            "fastcgi_params" | "scgi_params" | "uwsgi_params" => return "nginx",
            ".editorconfig" | ".npmrc" | ".pypirc" | "pip.conf" => {
                return "ini";
            }
            ".rprofile" => return "r",
            "mix.lock" => return "elixir",
            _ => {}
        }
        match name {
            ".bashrc" | ".bash_profile" | ".bash_login" | ".bash_logout" | ".profile"
            | ".envrc" => return "bash",
            "Gemfile" | "Rakefile" | "Podfile" | "Vagrantfile" | "Brewfile" => return "ruby",
            "Cargo.lock" | "Pipfile" | "poetry.lock" | "uv.lock" => return "toml",
            ".prettierrc.json" | ".babelrc" => return "json",
            _ => {}
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        // Preserve the established defaults for ambiguous suffixes unless
        // the first line or containing directory provides a stronger signal.
        let suffix = ext.to_ascii_lowercase();
        if matches!(suffix.as_str(), "tex" | "bas" | "cl" | "st" | "sql") {
            let prefix = header[..header.floor_char_boundary(HEADER_LIMIT)]
                .trim_start_matches('\u{feff}')
                .to_ascii_lowercase();
            for line in prefix.lines().map(str::trim_start) {
                let first = line.split_ascii_whitespace().next().unwrap_or("");
                match suffix.as_str() {
                    "tex"
                        if line.starts_with(r"\documentclass")
                            || line.starts_with(r"\documentstyle") =>
                    {
                        return "latex";
                    }
                    "tex"
                        if [r"\input plain", r"\magnification", r"\bye", r"\proclaim"]
                            .iter()
                            .any(|k| line.starts_with(k)) =>
                    {
                        return "tex";
                    }
                    "bas"
                        if line.starts_with("#lang")
                            || line.starts_with("#include once")
                            || line.starts_with("dim as ")
                            || line.starts_with("scope ") =>
                    {
                        return "freebasic";
                    }
                    "cl" if matches!(first, "implement" | "domains" | "clauses" | "predicates") => {
                        return "visualprolog";
                    }
                    "st" if matches!(
                        first,
                        "program" | "function_block" | "end_program" | "end_var" | "var_input"
                    ) =>
                    {
                        return "stx";
                    }
                    "sql"
                        if line.starts_with("set ansi_nulls ")
                            || line.starts_with("set quoted_identifier ")
                            || line.starts_with("use [")
                            || line.starts_with("declare @") =>
                    {
                        return "mssql";
                    }
                    _ => {}
                }
            }
        }
        if ext == "m" || ext.eq_ignore_ascii_case("pp") {
            let start = header[..header.floor_char_boundary(HEADER_LIMIT)]
                .trim_start_matches('\u{feff}')
                .trim_start();
            if ext == "m"
                && (start.starts_with('%')
                    || start.starts_with("function ")
                    || start.starts_with("classdef "))
            {
                return "matlab";
            }
            if ext.eq_ignore_ascii_case("pp")
                && (start.starts_with("class ")
                    || start.starts_with("node ")
                    || path.iter().any(|part| part == "manifests"))
            {
                return "puppet";
            }
        }
        if ext == "C" || ext == "H" {
            return "cpp";
        }
        if let Some(lang) = MODES
            .iter()
            .find(|m| m.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
        {
            return lang.id;
        }
    }
    let start = header[..header.floor_char_boundary(HEADER_LIMIT)]
        .trim_start_matches('\u{feff}')
        .trim_start();
    if start.starts_with("<?xml ") || start.starts_with("<svg ") || start.starts_with("<svg>") {
        return "xml";
    }
    if start.starts_with("%!PS-Adobe-") {
        return "postscript";
    }
    if start.starts_with("Windows Registry Editor Version ")
        || start.lines().next() == Some("REGEDIT4")
    {
        return "registry";
    }
    if start.starts_with("\x1b[") {
        return "escseq";
    }
    if start.starts_with("<?php") {
        return "php";
    }
    if start.starts_with("diff --git ") {
        return "diff";
    }
    if let Some(record) = start.lines().next().and_then(hex_record)
        && (start.contains('\n') || header.len() <= HEADER_LIMIT)
        && (0..record.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&record[i..i + 2], 16).unwrap())
            .fold(0u8, u8::wrapping_add)
            == 0
    {
        return "ihex";
    }
    script(header).unwrap_or(PLAIN)
}

pub fn resolve(automatic: &'static str, manual: Option<&str>, paged: bool) -> &'static str {
    if paged || !cfg!(feature = "syntax") {
        return PLAIN;
    }
    manual
        .and_then(mode)
        .filter(|m| m.id != AUTO)
        .map_or(automatic, |m| m.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intel_hex_header_can_detect_an_extensionless_image() {
        assert_eq!(
            detect(None, "\u{feff}:020000040001F9\r\n:00000001FF"),
            "ihex"
        );
        assert_eq!(detect(None, ":02000004000100"), PLAIN);
        assert_eq!(detect(None, ":020000040001"), PLAIN);
        assert_eq!(detect(Some(Path::new("log.txt")), ":00000001FF"), PLAIN);
    }

    #[test]
    fn dialects_use_bounded_header_hints_and_keep_extension_defaults() {
        for (file, default, header, specific) in [
            ("report.tex", "latex", r"\input plain", "tex"),
            ("demo.BAS", "vb", "#lang \"fb\"", "freebasic"),
            ("demo.cl", "lisp", "domains", "visualprolog"),
            ("demo.st", "smalltalk", "PROGRAM Main", "stx"),
            ("demo.sql", "sql", "\u{feff}SET ANSI_NULLS ON", "mssql"),
        ] {
            let path = Some(Path::new(file));
            assert_eq!(detect(path, ""), default);
            assert_eq!(detect(path, header), specific);
            assert_eq!(
                detect(path, &format!("{}\n{header}", " ".repeat(HEADER_LIMIT))),
                default
            );
        }
        for (suffix, id) in [
            (".tex", "latex"),
            (".escript", "erlang"),
            (".scm", "scheme"),
            (".f77", "f77"),
            (".f90", "f90"),
        ] {
            assert_eq!(choices(suffix)[0].id, id);
        }
        assert_eq!(choices("TeX")[0].id, "tex");
        assert_eq!(choices("ESCRIPT")[0].id, "escript");
    }

    #[test]
    fn unambiguous_modes() {
        let mut ids = std::collections::HashSet::new();
        let mut suffixes = std::collections::HashSet::new();
        for m in MODES {
            assert!(ids.insert(m.id));
            assert_eq!(choices(m.label)[0].id, m.id);
            for ext in m.extensions {
                assert!(suffixes.insert(ext));
                assert_eq!(detect(Some(Path::new(&format!("demo.{ext}"))), ""), m.id);
            }
        }
        assert_eq!(choices("Gemfile")[0].id, "ruby");
        assert_eq!(choices("GNUmakefile")[0].id, "make");
        assert_eq!(choices("Pipfile")[0].id, "toml");
        assert_eq!(choices("ts")[0].id, "typescript");
        assert_eq!(choices(".js")[0].id, "javascript");
        assert_eq!(choices("c#")[0].id, "csharp");
        assert!(choices("unknown").is_empty());
        assert_eq!(choices(".env.local")[0].id, "dotenv");
        assert_eq!(choices("CMakeLists.txt")[0].id, "cmake");
        assert_eq!(choices("Cargo.lock")[0].id, "toml");
        assert_eq!(choices("service.proto")[0].id, "proto");
        assert_eq!(choices("Dockerfile.dev")[0].id, "dockerfile");
        let mut headings = std::collections::HashSet::new();
        for (heading, items) in groups() {
            assert!(headings.insert(heading), "duplicate group {heading}");
            assert!(items.len() <= 15, "oversized group {heading}");
            for m in items {
                let initial = m.label.as_bytes()[0].to_ascii_uppercase();
                assert!(
                    (heading.as_bytes()[0]..=heading.rsplit(" – ").next().unwrap().as_bytes()[0])
                        .contains(&initial),
                    "{}",
                    m.label
                );
            }
        }
        assert_eq!(headings.len(), 17);
    }
    #[test]
    fn filenames_and_precedence() {
        for (name, expected) in [
            ("src/İzmir.🦀.d.TS", "typescript"),
            ("main.C", "cpp"),
            ("Makefile", "make"),
            ("CMakeLists.txt", "cmake"),
            ("Dockerfile.prod", "dockerfile"),
            ("Containerfile", "dockerfile"),
            (".env.development.local", "dotenv"),
            (".gitignore", "gitignore"),
            ("nginx.conf", "nginx"),
            ("Jenkinsfile", "groovy"),
            (".gitattributes", "gitattributes"),
            (".gitmodules", "gitconfig"),
            (".zshrc", "bash"),
            ("requirements.txt", "pip"),
            ("requirements.in", "pip"),
            (".vimrc", "viml"),
            ("theme.scss", "scss"),
            ("app.m", "objc"),
            ("site.pp", "pascal"),
            ("app/manifests/init.pp", "puppet"),
            ("view.html.j2", "jinja2"),
            ("x.fs", "f#"),
            ("Info.plist", "xml"),
            ("project.pbxproj", "text"),
            ("app.html.erb", "erb"),
            ("src/config.tfvars", "hcl"),
            ("main.c", "c"),
            (".github/workflows/test.YML", "yaml"),
            ("Cargo.lock", "toml"),
            ("some.lock", "text"),
            ("Gemfile", "ruby"),
            (".bashrc", "bash"),
            ("index.html", "html"),
            ("test.rs.txt", "text"),
        ] {
            assert_eq!(detect(Some(Path::new(name)), ""), expected);
        }
        assert_eq!(detect(Some(Path::new("x.txt")), "#!/bin/bash"), PLAIN);
        assert_eq!(detect(None, "echo hi"), PLAIN);
        assert_eq!(
            detect(Some(Path::new("square.m")), "function y = square(x)"),
            "matlab"
        );
        assert_eq!(
            detect(Some(Path::new("site.pp")), "class demo { }"),
            "puppet"
        );
    }
    #[test]
    fn script_headers() {
        let long = format!("#!{}python3x", " ".repeat(247));
        assert_eq!(detect(None, &long), PLAIN);
        for (header, expected) in [
            ("#!/usr/bin/env -S python3.12 -u\r\npass", "python"),
            ("#!/usr/bin/env NODE_ENV=test node", "javascript"),
            ("#!/usr/bin/env ts-node", "typescript"),
            ("\u{feff}#!/bin/sh", "bash"),
            ("#!/bin/notpython", "text"),
            ("#!/usr/bin/env julia", "julia"),
            ("#!/usr/bin/awk -f", "awk"),
            ("#!/usr/bin/env fish", "fish"),
            ("#!/bin/zsh", "bash"),
            ("#!/usr/bin/env pwsh", "powershell"),
            ("#!/usr/bin/env -S lua5.4 -i", "lua"),
            ("#!/usr/bin/perl -w", "perl"),
            ("#!/usr/bin/env Rscript", "r"),
            ("<?xml version='1.0'?>", "xml"),
            ("<?php echo 42;", "php"),
            ("diff --git a/foo b/foo", "diff"),
            ("#!/usr/bin/env python3x", "text"),
            ("comment\n#!/bin/bash", "text"),
        ] {
            assert_eq!(detect(Some(Path::new("run")), header), expected);
        }
    }
    #[test]
    fn manual_modes_and_paging() {
        assert_eq!(resolve("rust", Some("python"), true), PLAIN);
        if cfg!(feature = "syntax") {
            assert_eq!(resolve("rust", Some("text"), false), PLAIN);
            assert_eq!(resolve("rust", Some("unknown"), false), "rust");
            assert_eq!(resolve("rust", Some("auto"), false), "rust");
            assert_eq!(resolve("rust", Some("json"), false), "json");
        } else {
            assert_eq!(resolve("rust", Some("rust"), false), PLAIN);
        }
    }
}

#[cfg(all(test, feature = "syntax"))]
mod grammar_tests {
    use super::*;
    use gpui_kit::component::{
        highlighter::{HighlightTheme, SyntaxHighlighter},
        input::Rope,
    };

    // Exercise the same registry, queries and theme resolution as the editor.
    // SyntaxHighlighter::new silently falls back to plain text on a bad query.
    const SAMPLES: &[(&str, &str, &str)] = &[
        (
            "astro",
            "index.astro",
            "<h1>Hello {Astro.props.name}</h1>\n",
        ),
        ("cmake", "CMakeLists.txt", "project(Demo)\n"),
        (
            "diff",
            "update.patch",
            "--- a/file\n+++ b/file\n@@ -1 +1 @@\n-old\n+new\n",
        ),
        ("ejs", "app.ejs", "<h1><%= city %></h1>\n"),
        (
            "elixir",
            "main.ex",
            "defmodule Hello do\n  def city, do: \"İzmir\"\nend\n",
        ),
        ("erb", "index.html.erb", "<p><%= @city %></p>\n"),
        ("graphql", "q.gql", "query Hello { user { id } }\n"),
        ("kotlin", "main.kt", "fun main() { println(\"İzmir\") }\n"),
        ("lua", "init.lua", "local city = 'İzmir'\n"),
        ("make", "Makefile", "all: main.o\n\techo done\n"),
        ("php", "test.php", "<?php echo $city;\n"),
        (
            "proto",
            "test.proto",
            "syntax = \"proto3\";\nmessage User { string city = 1; }\n",
        ),
        (
            "scala",
            "demo.scala",
            "object Demo { val city = \"İzmir\" }\n",
        ),
        ("zig", "build.zig", "const std = @import(\"std\");\n"),
        ("bash", "deploy.sh", "echo \"İzmir\"\n"),
        ("c", "main.c", "int main(void) { return 0; }\n"),
        ("cpp", "main.cpp", "constexpr int answer = 42;\n"),
        (
            "csharp",
            "Main.cs",
            "class Demo { string name = \"İzmir\"; }\n",
        ),
        ("css", "style.css", "body { color: #123456; }\n"),
        (
            "go",
            "main.go",
            "package main\nfunc main() { println(\"İzmir\") }\n",
        ),
        ("html", "page.html", "<h1 title=\"City\">İzmir</h1>\n"),
        ("java", "Demo.java", "class Demo { int n = 7; }\n"),
        ("javascript", "app.mjs", "const city = 'İzmir';\n"),
        ("json", "package.json", "{\"city\":\"İzmir\"}\n"),
        ("markdown", "README.md", "# İzmir\n\n**Hello**\n"),
        ("python", "app.py", "def city():\n    return 'İzmir'\n"),
        ("ruby", "app.rb", "def city\n  'İzmir'\nend\n"),
        ("rust", "lib.rs", "pub const CITY: &str = \"İzmir\";\n"),
        (
            "sql",
            "cities.sql",
            "SELECT name FROM cities WHERE id = 42;\n",
        ),
        ("svelte", "Page.svelte", "<h1 class=\"city\">İzmir</h1>\n"),
        ("swift", "main.swift", "let city = \"İzmir\"\n"),
        ("toml", "Cargo.toml", "[package]\nname = \"rustpad\"\n"),
        ("tsx", "Card.tsx", "const city = <b>İzmir</b>;\n"),
        ("typescript", "app.ts", "const city: string = 'İzmir';\n"),
        ("yaml", "build.yml", "name: \"İzmir\"\nsteps: [1, 2]\n"),
    ];

    #[test]
    fn editor_grammars_parse_and_color_both_themes() {
        let mut tested = std::collections::HashSet::new();
        for &(name, file, code) in SAMPLES {
            assert!(tested.insert(name));
            let id = detect(Some(Path::new(file)), code);
            assert_eq!(id, name);
            let mut highlighter = SyntaxHighlighter::new(id);
            assert_eq!(
                highlighter.language().as_ref(),
                id,
                "{file} used a fallback"
            );
            assert!(highlighter.update(None, &Rope::from(code), None));
            let root = highlighter.tree().unwrap().root_node();
            assert!(!root.has_error(), "{file}: {}", root.to_sexp());
            for theme in [
                HighlightTheme::default_dark(),
                HighlightTheme::default_light(),
            ] {
                let styles = highlighter.styles(&(0..code.len()), theme.as_ref());
                assert!(
                    styles
                        .iter()
                        .all(|(range, _)| code.get(range.clone()).is_some()),
                    "invalid offset for {file}"
                );
                assert!(
                    styles
                        .iter()
                        .any(|(range, s)| !range.is_empty() && s.color.is_some()),
                    "no color for {file} in {}",
                    theme.name
                );
            }
        }
        for mode in &MODES[2..] {
            let is_tree = mode.engine == Engine::Tree;
            assert_eq!(
                tested.contains(mode.id),
                is_tree,
                "missing sample for {}",
                mode.id
            );
        }
    }

    #[test]
    fn html_colors_embedded_css_and_javascript() {
        let code =
            "<p>İzmir</p><style>body { color: red; }</style><script>const city = 1;</script>";
        let mut highlighter = SyntaxHighlighter::new("html");
        assert!(highlighter.update(None, &Rope::from(code), None));
        let theme = HighlightTheme::default_dark();
        let styles = highlighter.styles(&(0..code.len()), theme.as_ref());
        for token in ["color", "const"] {
            let start = code.find(token).unwrap();
            let expected = start..start + token.len();
            assert!(
                styles
                    .iter()
                    .any(|(range, s)| range == &expected && s.color.is_some()),
                "missing embedded token {token}"
            );
        }
    }

    #[test]
    fn template_and_graphql_tokens_are_colored() {
        let theme = HighlightTheme::default_dark();
        for (id, code, token) in [
            ("erb", "<% if @user %><%= @user %><% end %>", "if"),
            ("ejs", "<% const city = 'İzmir'; %>", "const"),
            ("graphql", "query Hello { user { id } }", "query"),
        ] {
            let mut parser = SyntaxHighlighter::new(id);
            assert!(parser.update(None, &Rope::from(code), None));
            let start = code.find(token).unwrap();
            let runs = parser.styles(&(0..code.len()), theme.as_ref());
            assert!(
                runs.iter().any(|(r, s)| r.start == start
                    && r.end == start + token.len()
                    && s.color.is_some()),
                "missing {id} token {token}: {runs:?}"
            );
        }
    }

    // The editor opens a document without waiting for the queries of its language.
    #[test]
    fn a_document_opened_without_queries_gets_the_same_colors() {
        let theme = HighlightTheme::default_dark();
        for (id, code) in [
            ("rust", "fn main() { println!(\"{}\", 1 + 2); }\n"),
            ("typescript", "const city: string = `İzmir ${1 + 2}`;\n"),
            ("erb", "<p><% if @user %><%= @user %><% end %></p>\n"),
            ("markdown", "# İzmir\n\n```python\ndef city(): pass\n```\n"),
        ] {
            let all = 0..code.len();
            let mut opened = SyntaxHighlighter::open(id);
            let start = Rope::from(&code[..code.len() - 1]);
            opened.update(None, &start, Some(std::time::Duration::ZERO));
            assert!(opened.update(None, &Rope::from(code), None));
            let mut full = SyntaxHighlighter::new(id);
            assert!(full.update(None, &Rope::from(code), None));
            let styles = full.styles(&all, theme.as_ref());
            assert!(styles.iter().any(|(_, s)| s.color.is_some()), "{id}");
            assert_eq!(opened.styles(&all, theme.as_ref()), styles, "{id}");
        }
    }

    #[test]
    fn plaintext_skips_tree_creation() {
        let mut highlighter = SyntaxHighlighter::new(PLAIN);
        assert!(highlighter.update(None, &Rope::from("let foo = 1;"), None));
        assert!(highlighter.tree().is_none());
    }
}
