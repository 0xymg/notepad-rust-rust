use super::{InputHighlighter, Lexer, Rope, factory, languages, rules};
use gpui_kit::component::highlighter::HighlightTheme;
use std::path::Path;

// Check a language-specific token, not just punctuation shared across modes.
const CASES: &[(&str, &str, &str, &str)] = &[
    ("batch", "build.cmd", "@echo off", "echo"),
    ("clojure", "app.clj", "(defn answer [] 42)", "defn"),
    (
        "csv",
        "names.csv",
        "name,\"İzmir, Türkiye\"",
        "\"İzmir, Türkiye\"",
    ),
    ("dart", "main.dart", "final city = 'İzmir';", "final"),
    ("dockerfile", "Dockerfile", "FROM alpine:3.20", "FROM"),
    ("dotenv", ".env.local", "PORT=3000", "PORT="),
    ("erlang", "app.erl", "-module(sample).", "-module"),
    ("gdscript", "game.gd", "extends Node2D", "extends"),
    ("gitignore", ".gitignore", "build/**/test", "**"),
    ("haskell", "Main.hs", "module Main where", "module"),
    ("hcl", "main.tf", "resource \"demo\" \"one\" {}", "resource"),
    ("ini", "app.ini", "[editor]\nsize=13", "[editor]"),
    ("json5", "demo.json5", "{ city: 'İzmir', }", "city:"),
    ("latex", "note.tex", r"\section{Hello}", r"\section"),
    ("nginx", "nginx.conf", "listen 443 ssl;", "listen"),
    ("objc", "main.m", "@interface App : NSObject", "@interface"),
    ("pascal", "main.pas", "begin end.", "begin"),
    ("perl", "demo.pl", "my $city = 'İzmir';", "$city"),
    ("powershell", "test.ps1", "Write-Host $name", "Write-Host"),
    ("prisma", "schema.prisma", "model User {}", "model"),
    ("properties", "config.properties", "city=İzmir", "city="),
    ("r", "main.R", "function(x) x+1", "function"),
    ("tsv", "table.tsv", "city\tİzmir", "İzmir"),
    ("vb", "app.vb", "Dim city As String", "Dim"),
    ("xml", "app.xml", "<city lang='tr'>İzmir</city>", "<city"),
];

#[test]
fn language_specific_tokens_on_both_themes() {
    let mut tested = std::collections::HashSet::new();
    for &(id, path, code, token) in CASES {
        assert!(tested.insert(id));
        assert_eq!(languages::detect(Some(Path::new(path)), code), id);
        let mut lexer = Lexer::new(id, rules::get(id).unwrap());
        lexer.reset(&Rope::from(code), 0);
        let start = code.find(token).unwrap();
        for theme in [
            HighlightTheme::default_light(),
            HighlightTheme::default_dark(),
        ] {
            let runs = lexer.styles(&(0..code.len()), theme.as_ref());
            assert!(
                runs.iter().any(|(r, s)| r.start <= start
                    && r.end >= start + token.len()
                    && s.color.is_some()),
                "{id}: {token}, {runs:?}"
            );
            let mut end = 0;
            for (r, _) in runs {
                assert_eq!(r.start, end);
                assert!(code.get(r.clone()).is_some() && !r.is_empty());
                end = r.end;
            }
            assert_eq!(end, code.len());
        }
    }
    assert_eq!(tested.len(), rules::NAMES.len());
}

#[test]
fn edits_recompute_multiline_state_and_clip_utf8() {
    let mut lexer = Lexer::new("xml", rules::get("xml").unwrap());
    for (open, expected) in [("<!--", "comment"), ("<a>", "tag")] {
        let code = format!("<!-- note -->\r\n{open}\r\n<cityİzmir>\r\n-->");
        lexer.reset(&Rope::from(code.as_str()), 1);
        let i = code.find("İzmir").unwrap();
        let range = i..i + "İzmir".len();
        let mut hits = vec![];
        lexer.visit(&range, |r, c| hits.push((r, c)));
        assert_eq!(hits, vec![(range, expected)]);
    }
}

#[test]
fn factory_covers_the_entire_menu_without_a_plain_text_fallback() {
    let create = factory();
    for mode in languages::MODES {
        if matches!(mode.id, languages::AUTO | languages::PLAIN) {
            assert!(create(mode.id).is_none());
        } else {
            assert_eq!(
                create(mode.id)
                    .unwrap_or_else(|| panic!("missing {}", mode.id))
                    .language()
                    .as_ref(),
                mode.id
            );
        }
    }
}

#[test]
#[ignore = "Run separately in release mode so each ruleset starts cold"]
fn benchmark_language_pipeline() {
    use std::{hint::black_box, time::Instant};

    let mut menus = Vec::with_capacity(101);
    for _ in 0..101 {
        let start = Instant::now();
        black_box(super::super::syntax::language_menu(languages::AUTO, &[]));
        menus.push(start.elapsed());
    }
    menus.sort_unstable();
    println!("Language menu median {:?}", menus[menus.len() / 2]);

    let theme = HighlightTheme::default_light();
    for pass in ["cold", "warm"] {
        let mut times = Vec::with_capacity(CASES.len());
        for &(id, _, code, _) in CASES {
            let text = Rope::from(code);
            let start = Instant::now();
            let mut lexer = Lexer::new(id, rules::get(id).unwrap());
            lexer.reset(&text, 0);
            black_box(lexer.styles(&(0..code.len()), theme.as_ref()));
            times.push((start.elapsed(), id));
        }
        times.sort_unstable();
        println!(
            "{pass} lexer median {:?}, slowest {:?}",
            times[times.len() / 2].0,
            times.last().unwrap()
        );
    }
}

#[test]
fn literal_user_keywords_and_block_comments() {
    let d = super::UserLanguage {
        name: "Demo".into(),
        keywords: "run c++ a.b".into(),
        ignore_case: true,
        line_comment: "//".into(),
        block_start: "/*".into(),
        block_end: "*/".into(),
        ..Default::default()
    };
    let rules = super::custom(&d).unwrap();
    let line = "RUN runner c++ axb a.b \"run\" /* run";
    let mut tokens = vec![];
    assert!(rules.line(line, false, |r, kind| tokens.push((&line[r], kind))));
    assert_eq!(
        tokens
            .iter()
            .filter(|(_, k)| *k == "keyword")
            .map(|(s, _)| *s)
            .collect::<Vec<_>>(),
        vec!["RUN", "c++", "a.b"]
    );
    assert!(!rules.line("ignored */ // end", true, |_, kind| assert_eq!(
        kind,
        "comment"
    )));
    assert_eq!(
        super::for_language(&[d], "udl:Demo")("udl:Demo")
            .unwrap()
            .language()
            .as_ref(),
        "udl:Demo"
    );
}
