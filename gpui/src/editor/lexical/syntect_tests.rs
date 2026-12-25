use super::languages::{Engine, MODES};
use gpui_kit::component::highlighter::{HighlightTheme, syntect_styles};

// A real file fragment for each entry, including languages with grammar aliases.
const SAMPLES: &[(&str, &str)] = &[
    ("actionscript", "class App { var n:Number = 42; }\n"),
    ("ada", "procedure Hello is begin null; end Hello;\n"),
    ("htaccess", "RewriteEngine On\n"),
    ("applescript", "display dialog \"İzmir\"\n"),
    ("adoc", "= My Document\n"),
    ("asp", "<% Dim name : name = \"İzmir\" %>\n"),
    ("asm", "mov eax, 42\n"),
    ("awk", "BEGIN { print \"İzmir\" }\n"),
    ("bibtex", "@book{sample, title = {Rust}}\n"),
    ("cabal", "name: hello\n"),
    ("cfml", "<cfset name = \"İzmir\">\n"),
    ("coffeescript", "square = (x) -> x * x\n"),
    ("crontab", "0 9 * * * /bin/date\n"),
    (
        "crystal",
        "class Hello\n  def version\n    42\n  end\nend\n",
    ),
    ("d", "int main() { return 42; }\n"),
    ("elm", "module Main exposing (main)\nmain = 42\n"),
    ("email", "Subject: Hello\nFrom: name@example.org\n\nBody\n"),
    ("f#", "let answer = 42\n"),
    (
        "f77",
        "C Fixed form\n      PROGRAM HELLO\n      PRINT *, 42\n      END\n",
    ),
    ("fish", "set city \"İzmir\"\n"),
    (
        "f90",
        "program demo\n  print *, \"Hello\"\nend program demo\n",
    ),
    ("gitattributes", "*.rs text eol=lf\n"),
    ("gitconfig", "[user]\n    name = Developer\n"),
    ("glsl", "uniform vec4 color;\n"),
    ("gnuplot", "plot sin(x) title \"wave\"\n"),
    ("dot", "digraph G { a -> b; }\n"),
    ("groovy", "def city = \"İzmir\"\n"),
    ("haml", "%h1.title Hello\n"),
    ("http", "GET /index.html HTTP/1.1\nHost: example.org\n\n"),
    ("jsp", "<h1><%= \"İzmir\" %></h1>\n"),
    ("jinja2", "{% if user %}{{ user.name }}{% endif %}\n"),
    ("jq", ".items[] | select(.id == 42)\n"),
    ("jsonnet", "local n = 42; { answer: n }\n"),
    ("julia", "function answer()\n    return 42\nend\n"),
    ("lean", "def answer : Nat := 42\n"),
    ("less", "@width: 10px; .box { width: @width; }\n"),
    ("lisp", " (defun answer () 42)\n"),
    ("livescript", "square = (x) -> x * x\n"),
    ("llvm", "define i32 @answer() { ret i32 42 }\n"),
    ("matlab", "function y = square(x)\ny = x.^2;\nend\n"),
    ("mediawiki", "== Title ==\n[[Page]]\n"),
    ("nim", "let city = \"İzmir\"\n"),
    ("ninja", "rule cc\n  command = cc -c $in -o $out\n"),
    ("nix", "let answer = 42; in answer\n"),
    ("nsis", "Name \"Example\"\n"),
    ("ocaml", "let answer = 42\n"),
    ("orgmode", "* TODO Write tests\n"),
    ("textproto", "name: \"İzmir\"\n"),
    ("puppet", "class demo { notify { \"hello\": } }\n"),
    ("purescript", "module Main where\nanswer = 42\n"),
    ("qml", "Rectangle { width: 42 }\n"),
    ("racket", "#lang racket\n(define answer 42)\n"),
    ("rego", "package example\ndefault allow = false\n"),
    ("re", "^[a-z]+[0-9]*$\n"),
    ("pip", "requests==2.31.0\n"),
    ("rst", "Title\n=====\n\n**bold**\n"),
    ("robot", "*** Test Cases ***\nExample\n    Log    Hello\n"),
    ("sass", "$color: #123456\n.title\n  color: $color\n"),
    ("scss", "$color: #123456; .title { color: $color; }\n"),
    ("slim", "h1.title Hello\n"),
    ("solidity", "contract Demo { uint public value = 42; }\n"),
    ("sml", "val answer = 42\n"),
    ("stylus", "body\n  color #123456\n"),
    (
        "systemverilog",
        "module demo; logic [3:0] value; endmodule\n",
    ),
    ("tcl", "set city \"İzmir\"\n"),
    ("textile", "h1. Heading\n"),
    ("twig", "{% if user %}{{ user.name }}{% endif %}\n"),
    ("verilog", "module demo; wire clk; endmodule\n"),
    ("viml", "let g:answer = 42\n"),
    ("vue", "<template><p>{{ city }}</p></template>\n"),
    (
        "vyper",
        "@external\ndef answer() -> uint256:\n    return 42\n",
    ),
    ("wgsl", "fn answer() -> i32 { return 42; }\n"),
];

#[test]
fn syntect_samples_color_both_themes() {
    let ids = MODES
        .iter()
        .filter(|m| m.engine == Engine::Syntect)
        .map(|m| m.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), SAMPLES.len());
    assert_eq!(ids, SAMPLES.iter().map(|(id, _)| *id).collect());
    let mut failures = Vec::new();
    for &(id, code) in SAMPLES {
        for theme in [
            HighlightTheme::default_dark(),
            HighlightTheme::default_light(),
        ] {
            let runs = syntect_styles(id, code, theme.as_ref());
            if !runs.iter().any(|(r, s)| !r.is_empty() && s.color.is_some()) {
                failures.push((id, theme.name.clone()));
                continue;
            }
            let mut end = 0;
            for (r, _) in runs {
                assert_eq!(end, r.start, "{id}");
                assert!(code.get(r.clone()).is_some() && !r.is_empty(), "{id}");
                end = r.end;
            }
            assert_eq!(end, code.len(), "{id}");
        }
    }
    assert!(failures.is_empty(), "Missing colors: {failures:?}");
}

#[test]
fn script_comments_do_not_stop_the_editor() {
    use gpui_kit::component::highlighter::syntect_code;
    use std::{sync::mpsc, thread, time::Duration};
    // Syntect repeated two rules at one position forever on these statements.
    let script = "x++ /* two */\na b /* two */\n";
    let page = format!("<script>\n{script}</script>\n");
    let mut results = Vec::new();
    for id in [
        "js", "vue", "jsp", "asp", "twig", "cfml", "qml", "slim", "textile",
    ] {
        let text = if id == "js" { script } else { &page }.to_owned();
        let (done, result) = mpsc::channel();
        thread::spawn(move || done.send(syntect_code(id, &text)));
        results.push((id, result));
    }
    for (id, result) in results {
        let code = result
            .recv_timeout(Duration::from_secs(20))
            .unwrap_or_else(|_| panic!("{id} never finishes"))
            .expect("a known language");
        assert!(code.contains("x++"), "{id}: {code}");
        assert!(!code.contains("two"), "{id} misses the comments: {code}");
    }
}

#[test]
fn rules_find_what_the_plain_engine_finds() {
    use syntect::parsing::{Regex, Region};
    // An automaton looks for a place to start, but it cannot run all of these.
    const RULES: &[&str] = &[
        r"\b(?:if|let|aab)\b",
        r"\Bb|\b(let|if)\s+(?=\w)",
        r#"(?<!\\)""#,
        r"(?<=[$@])\w+",
        r"(?=\{)",
        r"(?!\s)\b\w+",
        r#"(['"`]).*?\1"#,
        r"(\w)(?i:\1)?",
        r"(?>a+)b",
        r"(?:a|(?=b))*b",
        r"(?:(?=a)a?|b){2,3}?$",
        r"[^\x00-\x7F]+",
        r"[çş]\w*",
        r"[^\w\s]+",
        r"(?i)straße|k|\bi",
        r"^\s*(#+)(?!#)",
        r"^(?!\s*$)",
        r"$\n?",
        r"\h+",
        r"[[:alpha:]_]+",
    ];
    const PIECES: &[&str] = &[
        "let ", "if", "x", "a", "aab", "b", "\\", "\"", "'", "`", "$", "@", "{", "}", "#", " ",
        "\t", "\n", "ş", "ç", "İ", "ı", "ſ", "\u{212a}", "Straße", "STRASSE", "東京", "🦀",
        "e\u{301}", "0fF",
    ];
    let mut state = 1u64;
    let mut below = |end: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % end as u64) as usize
    };
    for rule in RULES {
        let plain = fancy_regex::RegexBuilder::new(rule)
            .oniguruma_mode(true)
            .build()
            .unwrap();
        let (regex, mut region) = (Regex::new(rule.to_string()), Region::new());
        let mut matches = 0;
        for _ in 0..300 {
            let text: String = (0..below(12))
                .map(|_| PIECES[below(PIECES.len())])
                .collect();
            for begin in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
                let place = format!("{rule} from {begin} in {text:?}");
                let expected = plain.captures_from_pos(&text, begin).unwrap();
                let found = regex.search(&text, begin, text.len(), Some(&mut region));
                assert_eq!(found, expected.is_some(), "{place}");
                let Some(groups) = expected else { continue };
                for i in 0..=groups.len() {
                    let group = groups.get(i).map(|m| (m.start(), m.end()));
                    assert_eq!(region.pos(i), group, "group {i} of {place}");
                }
                matches += 1;
            }
        }
        assert!(matches > 0, "{rule} never matches");
    }
}

// Edit a document at random while chunks of it are away, then compare it with
// one parse of the final text.
fn edit_at_random(id: &str, seed: u64) {
    use super::super::input::{InputEdit, Point, Rope, RopeExt};
    use gpui_kit::component::highlighter::{
        SyntectDocument, syntect_code, syntect_folds, syntect_names,
    };
    use std::time::Duration;
    // These open and close whatever a language carries across lines.
    const PIECES: &[&str] = &[
        "\n",
        "\n\n",
        "{",
        "}",
        " {\n",
        "\n}\n",
        "/*",
        "*/",
        "//",
        "#",
        "\"",
        "'",
        "`",
        "'''",
        "<!--",
        "-->",
        "<script>\n",
        "</script>\n",
        "x",
        "é",
        "👩‍💻",
        "  ",
        ";",
        "=====\n",
        "\r\n",
    ];
    let mut state = seed;
    let mut below = |end: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % end as u64) as usize
    };
    let own = SAMPLES.iter().find(|sample| sample.0 == id).unwrap().1;
    let mut text = Rope::new();
    let mut document = SyntectDocument::new(id).unwrap();
    let mut away = None;
    for step in 0..48 {
        let len = text.len();
        let start = text.floor_char_boundary(below(len + 1));
        let end = match below(4) {
            0 => text.ceil_char_boundary((start + below(40)).min(len)),
            _ => start,
        };
        let mut inserted = String::new();
        for _ in 0..if step == 0 { 24 } else { below(3) } {
            inserted.push_str(match below(4) {
                0 => own,
                1 => SAMPLES[below(SAMPLES.len())].1,
                _ => PIECES[below(PIECES.len())],
            });
        }
        text.replace(start..end, &inserted);
        let edit = InputEdit {
            start_byte: start,
            old_end_byte: end,
            new_end_byte: start + inserted.len(),
            start_position: Point::new(0, 0),
            old_end_position: Point::new(0, 0),
            new_end_position: Point::new(0, 0),
        };
        document.edit(&edit, &text);
        if below(2) == 0 {
            // A chunk of one line, or of all that is left.
            let budget = [Duration::ZERO, Duration::MAX][below(2)];
            match away.take() {
                Some(chunk) => drop(document.accept(chunk)),
                None => away = document.next_chunk().map(|chunk| chunk.parse(budget)),
            }
        }
        if step % 8 != 7 {
            continue;
        }
        let mut late = away.take();
        if below(2) == 0
            && let Some(chunk) = late.take()
        {
            document.accept(chunk);
        }
        document.finish();
        if let Some(chunk) = late {
            assert!(document.accept(chunk).is_empty());
        }
        let text = text.to_string();
        let names = syntect_names(id, &text).unwrap();
        assert_eq!(
            document.highlights(&(0..text.len())),
            names,
            "{id} {text:?}"
        );
        let folds = syntect_folds(&syntect_code(id, &text).unwrap());
        assert_eq!(document.folds(), folds, "{id} {text:?}");
    }
}

#[test]
fn edits_match_a_full_parse() {
    std::thread::scope(|scope| {
        for part in SAMPLES.chunks(SAMPLES.len().div_ceil(4)) {
            scope.spawn(move || {
                for (id, _) in part {
                    for seed in 1..=2 {
                        edit_at_random(id, seed);
                    }
                }
            });
        }
    });
}

#[test]
#[ignore = "Run separately to include first use of the syntax collection"]
fn benchmark_syntect() {
    use std::{hint::black_box, time::Instant};
    let create = super::factory();
    let theme = HighlightTheme::default_dark();
    let start = Instant::now();
    black_box(create("vue").unwrap());
    println!("Syntect first lookup {:?}", start.elapsed());
    for pass in ["cold", "warm"] {
        let mut times = Vec::with_capacity(SAMPLES.len());
        for &(id, code) in SAMPLES {
            let start = Instant::now();
            black_box(syntect_styles(id, code, theme.as_ref()));
            times.push((start.elapsed(), id));
        }
        times.sort_unstable();
        println!(
            "{pass} Syntect median {:?}, slowest {:?}",
            times[times.len() / 2].0,
            times.last().unwrap()
        );
    }
}
