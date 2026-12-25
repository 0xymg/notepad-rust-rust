"""Expose both of GPUI Component 1.0.0's highlighters in the staged build."""
import os
from pathlib import Path
import shutil
import subprocess

stage = Path(__file__).resolve().parents[1] / "target/gpui-compat"
registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
source = next(registry.glob("index.crates.io-*/gpui-component-1.0.0"), None)
if source is None:
    raise SystemExit("Fetch gpui-component 1.0.0 before running the offline build.")
dest = stage / "gpui-component"
marker = dest / ".ready"
graphql = Path(__file__).with_name("graphql-highlights.scm")
syntect = Path(__file__).resolve().parents[1] / "gpui/src/editor/lexical/syntect.rs"
shared = syntect.with_name("shared.rs")
queries_patch = (Path(__file__).with_name("patches") / "gpui-component-queries.patch").read_bytes()
signature = (Path(__file__).read_bytes() + graphql.read_bytes() + syntect.read_bytes()
             + shared.read_bytes() + queries_patch)


def replace_once(path, before, after):
    text = path.read_text()
    if text.count(before) != 1:
        raise SystemExit(f"Unexpected highlighter source in {path}")
    path.write_text(text.replace(before, after))


if not marker.exists() or marker.read_bytes() != signature:
    marker.unlink(missing_ok=True)
    shutil.copytree(source, dest, dirs_exist_ok=True)
    base = dest / "src/highlighter"
    module = base / "mod.rs"
    # Compile the queries of a language once for all documents, and never on the main thread.
    # The original does it for every document, and for embedded languages with every key until
    # a parse has landed. Such a parse used to be started by every key as well.
    subprocess.run(["/usr/bin/patch", "-f", "-s", "-F0", "-p2"], cwd=dest,
                   input=queries_patch, check=True)
    shutil.copyfile(shared, base / "nrr_shared.rs")
    # Compile Syntect alongside Tree-sitter. Keep the default adapter unchanged.
    replace_once(module, '''#[cfg(all(feature = "syntect", not(feature = "tree-sitter")))]
mod syntect_backend;''', '''#[cfg(feature = "syntect")]
#[allow(dead_code)]
mod syntect_backend;''')
    with module.open("a") as out:
        out.write("""
#[cfg(feature = "tree-sitter")]
mod nrr_shared;
#[cfg(feature = "tree-sitter")]
pub fn tree_sitter_factory() -> gpui_base::input::InputHighlighterFactory {
    input_highlighter_factory()
}
#[cfg(feature = "syntect")]
pub fn syntect_factory() -> gpui_base::input::InputHighlighterFactory {
    syntect_backend::input_highlighter_factory()
}
#[cfg(feature = "syntect")]
pub fn syntect_styles(language: &str, code: &str, resolver: &dyn gpui_base::input::HighlightStyleResolver)
    -> Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> {
    syntect_backend::highlight_code(language, code, resolver)
}
""")
    # Parse again only what an edit changes. The original reads the whole text.
    shutil.copyfile(syntect, base / "nrr_syntect.rs")
    syn = base / "syntect_backend.rs"
    replace_once(syn, "Box::new(SyntectInputHighlighter::new(language, syntax))",
                 "Box::new(nrr_syntect::Highlighter::new(language, syntax))")
    # Reuse the parsed scopes for brace folding and declaration scanning. Keep
    # offsets and line breaks identical.
    with syn.open("a") as out:
        out.write(r"""
#[path = "nrr_syntect.rs"]
mod nrr_syntect;
pub use nrr_syntect::SyntectDocument;
fn code_only(text: &str, runs: &Highlights) -> String {
    let mut bytes = text.as_bytes().to_vec();
    for (range, name) in runs {
        if name.starts_with("comment") || name.starts_with("string") {
            for b in &mut bytes[range.clone()] {
                if !matches!(*b, b'\r' | b'\n') { *b = b' '; }
            }
        }
    }
    String::from_utf8(bytes).expect("whole character ranges")
}
pub fn syntect_code(language: &str, text: &str) -> Option<String> {
    Some(code_only(text, &parse(find_syntax(language)?, text)))
}
pub fn syntect_folds(code: &str) -> Vec<FoldRange> { brace_fold_ranges(code) }
pub fn syntect_names(language: &str, text: &str) -> Option<Vec<(Range<usize>, &'static str)>> {
    Some(parse(find_syntax(language)?, text))
}
""")
    replace_once(base / "input_adapter.rs", "fn extract_fold_ranges(tree:",
                 "pub fn extract_fold_ranges(tree:")
    with module.open("a") as out:
        out.write("""
#[cfg(feature = "tree-sitter")]
pub use input_adapter::extract_fold_ranges;
#[cfg(feature = "syntect")]
pub use syntect_backend::{SyntectDocument, syntect_code, syntect_folds, syntect_names};
""")
    # Let the enclosing markup.heading scope style reStructuredText underlines.
    replace_once(base / "syntect_backend.rs",
                 '|| is("punctuation.definition.comment")',
                 '|| is("punctuation.definition.comment") || is("punctuation.definition.heading")')
    # The built-in themes may specify font weight alone for headings.
    replace_once(base / "syntect_backend.rs",
                 'runs.push((start..end, resolver.style(name).unwrap_or_default()));',
                 """let mut style = resolver.style(name).unwrap_or_default();
        if *name == "title" && style.color.is_none() {
            style.color = resolver.style("keyword").and_then(|s| s.color);
        }
        runs.push((start..end, style));""")
    # The pinned version has an empty GraphQL query and uses EJS for ERB.
    languages = base / "languages.rs"
    shutil.copyfile(graphql, base / graphql.name)
    replace_once(languages, '(tree_sitter_graphql::LANGUAGE, "", "", "")',
                 '(tree_sitter_graphql::LANGUAGE, include_str!("graphql-highlights.scm"), "", "")')
    erb = """Self::Erb => (
                tree_sitter_embedded_template::LANGUAGE,
                tree_sitter_embedded_template::HIGHLIGHTS_QUERY,
                tree_sitter_embedded_template::INJECTIONS_EJS_QUERY,"""
    replace_once(languages, erb, erb.replace("EJS", "ERB"))
    replace_once(languages, "            _ => {}\n        }\n\n        languages.into_iter()", """
            #[cfg(feature = "tree-sitter-erb")]
            Self::Erb => languages.extend(["html", "ruby"]),
            #[cfg(feature = "tree-sitter-ejs")]
            Self::Ejs => languages.extend(["html", "javascript"]),
            _ => {}
        }

        languages.into_iter()""")
    with (dest / "Cargo.toml").open("a") as out:
        out.write("""
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(target_os, values("qnx"))'] }
""")
    marker.write_bytes(signature)
with (stage / os.environ.get("NRR_PATCH_CONFIG", "config.toml")).open("a") as config:
    config.write(f'gpui-component = {{ path = "{dest}" }}\n')
