"""Speed up Syntect 5.3.0 in the staged build, and keep it from hanging."""
import os
from pathlib import Path
import shutil

root = Path(__file__).resolve().parents[1]
stage = root / "target/gpui-compat"
registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
source = next(registry.glob("index.crates.io-*/syntect-5.3.0"), None)
if source is None:
    raise SystemExit("Fetch syntect 5.3.0 before running the offline build.")
dest = stage / "syntect"
marker = dest / ".ready"
regex = root / "gpui/src/editor/lexical/syntect_regex.rs"
signature = Path(__file__).read_bytes() + regex.read_bytes()


def patch(path, *changes):
    text = (dest / path).read_text()
    for old, new in changes:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    (dest / path).write_text(text)


if not marker.exists() or marker.read_bytes() != signature:
    marker.unlink(missing_ok=True)
    shutil.copytree(source, dest, dirs_exist_ok=True)
    # Search for a place to start before running a rule. See the file itself.
    shutil.copyfile(regex, dest / "src/parsing/nrr_regex.rs")
    text = (dest / "src/parsing/regex.rs").read_text()
    fancy = '#[cfg(all(feature = "regex-fancy", not(feature = "regex-onig")))]\n'
    before, _, after = text.partition(fancy)
    module, _, tests = after.partition("#[cfg(test)]\nmod tests {\n")
    assert module.startswith("mod regex_impl {\n") and tests
    patch("src/parsing/regex.rs", (module, '#[path = "nrr_regex.rs"]\nmod regex_impl;\n\n'))
    patch("Cargo.toml", ("[dependencies.regex-syntax]\n",
                         '[dependencies.regex-automata]\nversion = "0.4"\n\n[dependencies.regex-syntax]\n'))
    parser = "src/parsing/parser.rs"
    # A rule that repeats what an earlier one matched, like the end of a
    # heredoc, was compiled again for every search.
    patch(parser, ("use super::regex::Region;\n", "use super::regex::{Regex, Region};\n"),
          ("use std::collections::HashMap;\n",
           "use std::cell::RefCell;\nuse std::collections::HashMap;\nuse std::rc::Rc;\n"),
          ("        let (regex, can_cache) = match (match_pat.has_captures, captures) {\n",
           "        let with_refs;\n"
           "        let (regex, can_cache) = match (match_pat.has_captures, captures) {\n"),
          ("                (&match_pat.regex_with_refs(region, s), false)\n",
           "                with_refs = nrr_recent(match_pat.regex_with_refs(region, s));\n"
           "                (&*with_refs, false)\n"),
          ("impl ParseState {\n", """/// The same rule as this thread compiled it lately.
fn nrr_recent(rule: Regex) -> Rc<Regex> {
    thread_local!(static RECENT: RefCell<Vec<Rc<Regex>>> = const { RefCell::new(Vec::new()) });
    RECENT.with_borrow_mut(|recent| {
        let known = recent.iter().position(|regex| **regex == rule);
        let regex = known.map_or_else(|| Rc::new(rule), |at| recent.remove(at));
        recent.truncate(31);
        recent.insert(0, regex.clone());
        regex
    })
}

impl ParseState {
"""))
    # The library only notices a push and a pop that undo each other without
    # consuming text. Two such "set" rules follow each other as well: the
    # JavaScript syntax does that for "x++ /* note */", and the line never ends.
    patch(parser, ("""        let mut non_consuming_push_at = (0, 0);

        while""", """        let mut non_consuming_push_at = (0, 0);
        let (mut at, mut steps) = (0, 0usize);
        let mut earlier = (Vec::new(), Vec::new(), (0, 0));

        while"""),
          ("""            &mut non_consuming_push_at,
            &mut res,
        )? {}

        Ok(res)
""", """            &mut non_consuming_push_at,
            &mut res,
        )? {
            // The next step depends on nothing but this state, so meeting it
            // twice at one position means it returns forever.
            if match_start > at {
                (at, steps) = (match_start, 0);
                continue;
            }
            steps += 1;
            if steps < 8 {
                continue;
            }
            let now = (&self.stack, &self.proto_starts, non_consuming_push_at);
            if (&earlier.0, &earlier.1, earlier.2) == now {
                // Go on after the next character, as for the pop above.
                match line[at..].chars().next() {
                    Some(next) => match_start += next.len_utf8(),
                    None => break,
                }
            } else if steps.is_power_of_two() {
                earlier = (now.0.clone(), now.1.clone(), now.2);
            }
        }

        Ok(res)
"""))
    marker.write_bytes(signature)
with (stage / os.environ.get("NRR_PATCH_CONFIG", "config.toml")).open("a") as config:
    config.write(f'syntect = {{ path = "{dest}" }}\n')
