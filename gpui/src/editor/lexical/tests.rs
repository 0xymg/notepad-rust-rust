use super::{InputHighlighter, Lexer, Rope, factory, languages, rules};
use gpui_kit::component::highlighter::HighlightTheme;
use std::path::Path;

// Check a language-specific token, not just punctuation shared across modes.
const CASES: &[(&str, &str, &str, &str)] = &[
    (
        "asn1",
        "object.mib",
        "User ::= SEQUENCE { age INTEGER }",
        "SEQUENCE",
    ),
    (
        "avs",
        "edit.avs",
        r#"AviSource("sample.avi").Trim(5, 120)"#,
        "AviSource",
    ),
    (
        "baanc",
        "cost.cln",
        "select price from orders\nselectdo\nendselect",
        "selectdo",
    ),
    (
        "blitzbasic",
        "draw.bb",
        "Graphics3D 640,480,32",
        "Graphics3D",
    ),
    (
        "csound",
        "demo.orc",
        "instr 2\n aSig oscili 0.1, 220\nendin",
        "oscili",
    ),
    (
        "errorlist",
        "report.err",
        "src/main.rs:18:4: error: expected a name",
        "error",
    ),
    (
        "escseq",
        "color.ANS",
        "İzmir \x1b[38;5;202mhello\x1b[0m",
        "\x1b[38;5;202m",
    ),
    (
        "escript",
        "demo.src",
        "program demo()\n  var x := 2;\nendprogram",
        "endprogram",
    ),
    ("forth", "cube.fth", ": cube DUP DUP * * ;", "DUP"),
    (
        "freebasic",
        "math.bi",
        "Declare Function Sq (ByVal v As Integer) As Integer",
        "ByVal",
    ),
    ("gui4cli", "form.gui", "XBUTTON 20 10 80 20 OK", "XBUTTON"),
    (
        "hollywood",
        "show.hws",
        "@DISPLAY {Width = 640, Height = 480}",
        "@DISPLAY",
    ),
    ("kix", "login.kix", "? @USERID + @DOMAIN", "@USERID"),
    (
        "mssql",
        "lookup.tsql",
        "SELECT TOP 10 [Order ID] FROM #Recent",
        "[Order ID]",
    ),
    ("mmixal", "hello.mms", "Main LDA $255,Message", "$255"),
    (
        "nfo",
        "details.nfo",
        "╔══════╗\n║ Demo ║\n╚══════╝",
        "╔══════╗",
    ),
    (
        "nncrontab",
        "tasks.tab",
        "#( Daily\nTime: 0 8 * * *\nAction:\n)#",
        "Time:",
    ),
    (
        "oscript",
        "example.osx",
        "function Dynamic Count(Assoc entry)",
        "Dynamic",
    ),
    (
        "postscript",
        "sample.ps",
        "%!PS-Adobe-3.0\n/Times-Roman findfont 12 scalefont setfont",
        "/Times-Roman",
    ),
    (
        "purebasic",
        "form.pb",
        "Procedure.i Add(a.i,b.i)\n ProcedureReturn a + b\nEndProcedure",
        "ProcedureReturn",
    ),
    (
        "raku",
        "test.raku",
        "my $*city = 'İzmir'; say $*city;",
        "$*city",
    ),
    (
        "rebol",
        "view.reb",
        "REBOL [Title: {Hello}]\nprint 20x10",
        "Title:",
    ),
    (
        "registry",
        "app.reg",
        r"[HKEY_CURRENT_USER\Software\Demo]",
        r"[HKEY_CURRENT_USER\Software\Demo]",
    ),
    (
        "rc",
        "dialog.rc",
        r#"IDD_TEST DIALOGEX 0,0,120,56"#,
        "DIALOGEX",
    ),
    (
        "sas",
        "analysis.sas",
        "proc means data=work.sales; var total; run;",
        "means",
    ),
    ("scheme", "math.scm", "(define (sq x) (* x x))", "define"),
    (
        "smalltalk",
        "counter.st",
        "value ifTrue: [ ^#ready ]",
        "ifTrue:",
    ),
    (
        "spice",
        "filter.cir",
        "R1 in out 4.7k\n.tran 1u 20m",
        ".tran",
    ),
    (
        "stx",
        "motor.stx",
        "FUNCTION_BLOCK Motor\nVAR_INPUT\n  On : BOOL;\nEND_VAR",
        "VAR_INPUT",
    ),
    ("srec", "firmware.s19", "S10500000102F7", "S1"),
    ("tehex", "memory.tek", "%10626800000000FF", "%106"),
    ("tex", "math.plaintex", r"\def\double#1{#1#1}", r"\def"),
    (
        "txt2tags",
        "notes.t2t",
        "== Chapter ==\n**hello**",
        "== Chapter ==",
    ),
    (
        "visualprolog",
        "list.pro",
        "predicates\n    size : (integer*) -> integer.",
        "predicates",
    ),
    (
        "autoit",
        "Window.AU3",
        "Func GetName()\n    Return @UserName\nEndFunc",
        "@UserName",
    ),
    ("batch", "build.cmd", "@echo off", "echo"),
    ("clojure", "app.clj", "(defn answer [] 42)", "defn"),
    (
        "cobol",
        "main.COB",
        "000100     DISPLAY 'Hello'.",
        "DISPLAY",
    ),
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
    ("inno", "setup.ISS", "[Setup]\nAppName=Demo", "AppName="),
    ("ihex", "firmware.HEX", ":020000040001F9", "04"),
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
    (
        "vhdl",
        "counter.VHDL",
        "signal clock : std_logic := '0';",
        "std_logic",
    ),
    ("xml", "app.xml", "<city lang='tr'>İzmir</city>", "<city"),
];

#[test]
fn added_modes_fold_at_their_structural_boundaries() {
    type Case = (&'static str, &'static str, &'static [(usize, usize)]);
    let cases: &[Case] = &[
        (
            "autoit",
            "#Region UI\r\nFunc Window()\r\nIf $visible Then\r\nShow()\r\nEndIf\r\nEndFunc\r\n#EndRegion",
            &[(0, 6), (1, 5), (2, 4)],
        ),
        (
            "cobol",
            "000100 IDENTIFICATION DIVISION.\n000200 PROGRAM-ID. SHOW-NAME.\n000300 PROCEDURE DIVISION.\n000400 START-UP SECTION.\n000500 GO-AHEAD.\n000600     DISPLAY 'Ada'.\n000700     GOBACK.",
            &[(0, 1), (2, 6), (3, 6), (4, 6)],
        ),
        (
            "inno",
            "[Setup]\nAppName=Demo\n[Code]\nprocedure Start;\nbegin\n  Log('Demo');\nend;",
            &[(0, 1), (2, 6), (4, 6)],
        ),
        (
            "ihex",
            ":020000040001F9\n:0100100001EE\n:0100110002EC\n:00000001FF",
            &[(0, 2)],
        ),
        (
            "vhdl",
            "entity Counter is\nport (clock : in bit);\nend entity Counter;\narchitecture RTL of Counter is\nbegin\n  tick: process(clock)\n  begin\n    if clock = '1' then\n      null;\n    end if;\n  end process tick;\nend RTL;",
            &[(0, 2), (3, 11), (5, 10), (7, 9)],
        ),
    ];
    for (id, source, expected) in cases {
        let text = Rope::from(*source);
        let mut lexer = Lexer::new(id, rules::get(id).unwrap());
        lexer.reset(&text, 0);
        let folds = lexer.fold_ranges(&text);
        assert_eq!(
            folds
                .iter()
                .map(|f| (f.start_line, f.end_line))
                .collect::<Vec<_>>(),
            *expected,
            "{id}",
        );
    }
}

#[test]
fn autoit_comment_aliases_are_case_insensitive_across_visible_ranges() {
    let code = "#Comments-Start\r\nFunc Hidden()\r\n#CE\r\nFUNC Shown()";
    let mut lexer = Lexer::new("autoit", rules::get("autoit").unwrap());
    lexer.reset(&Rope::from(code), 0);
    for (token, expected) in [("Func", "comment"), ("FUNC", "keyword")] {
        let start = code.find(token).unwrap();
        let range = start..start + token.len();
        let mut hits = vec![];
        lexer.visit(&range, |r, class| hits.push((r, class)));
        assert_eq!(hits, [(range, expected)]);
    }
}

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
fn custom_numeric_rules_leave_basic_comments_and_strings_intact() {
    let mut numbers = rspad::recovery::preferences::UserNumbers {
        decimal_separator: 1,
        ..Default::default()
    };
    numbers.lists[1] = vec!["0x".into()];
    numbers.lists[2] = vec!["F".into()];
    let d = super::UserLanguage {
        numbers: Some(numbers),
        ignore_case: true,
        line_comment: "#".into(),
        ..Default::default()
    };
    let rules = super::custom(&d).unwrap();
    let mut hits = vec![];
    let line = r#"0xf0 "0xff" 1,5 # 0xF"#;
    rules.line(line, false, |r, kind| {
        if kind == "number" {
            hits.push(&line[r]);
        }
    });
    assert_eq!(hits, ["0xf0", "1,5"]);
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

#[test]
fn reference_menu_maps_to_distinct_working_modes() {
    let create = factory();
    let mut ids = std::collections::HashSet::new();
    let mut labels = std::collections::HashSet::new();
    assert_eq!(languages::MODES.len() - 2, 171);
    for line in include_str!("../../../../docs/language-coverage.md")
        .lines()
        .skip_while(|l| !l.starts_with("| Reference |"))
        .skip(2)
        .take_while(|l| l.starts_with("| "))
    {
        let parts: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
        let [label, id, engine] = parts[..] else {
            panic!("{line}")
        };
        assert!(ids.insert(id) && labels.insert(label), "{line}");
        let mode = languages::MODES
            .iter()
            .find(|m| m.id == id)
            .unwrap_or_else(|| panic!("Missing mode for {line}"));
        assert_eq!(format!("{:?}", mode.engine), engine, "{label}");
        assert_eq!(create(id).unwrap().language().as_ref(), id);
    }
    assert_eq!(ids.len(), 93);
}

#[test]
fn multiline_comment_colors_and_real_fold_boundaries() {
    use gpui_kit::component::highlighter::{
        SyntaxHighlighter, extract_fold_ranges, syntect_code, syntect_folds, syntect_styles,
    };
    let rust = "fn show() {\n /* note\n } hidden\n */\n display();\n}\n";
    let action = "function show() {\n /* note\n } hidden\n */\n display();\n}\n";
    let auto = "Func show()\n #cs\n EndFunc hidden\n #ce\n display()\nEndFunc\n";
    let mut tree = SyntaxHighlighter::new("rust");
    let rope = Rope::from(rust);
    assert!(tree.update(None, &rope, None));
    let local = Rope::from(auto);
    let mut lexer = Lexer::new("autoit", rules::get("autoit").unwrap());
    lexer.reset(&local, 0);
    let code = syntect_code("actionscript", action).unwrap();
    assert!(!code.contains("hidden"));
    for (id, folds) in [
        ("rust", extract_fold_ranges(tree.tree().unwrap(), &rope)),
        ("actionscript", syntect_folds(&code)),
        ("autoit", lexer.fold_ranges(&local)),
    ] {
        assert!(
            folds.iter().any(|f| f.start_line == 0 && f.end_line == 5),
            "{id} {folds:?}"
        );
        assert!(
            !folds.iter().any(|f| f.start_line == 0 && f.end_line == 2),
            "{id}"
        );
    }
    for theme in [
        HighlightTheme::default_dark(),
        HighlightTheme::default_light(),
    ] {
        for (src, runs) in [
            (rust, tree.styles(&(0..rust.len()), theme.as_ref())),
            (
                action,
                syntect_styles("actionscript", action, theme.as_ref()),
            ),
            (auto, lexer.styles(&(0..auto.len()), theme.as_ref())),
        ] {
            let i = src.find("hidden").unwrap();
            assert!(
                runs.iter()
                    .any(|(r, s)| r.contains(&i) && s.color.is_some()),
                "{src}"
            );
        }
    }
}
