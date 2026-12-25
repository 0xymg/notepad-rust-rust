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
