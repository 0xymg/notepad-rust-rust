"""Keep Syntect 5.3.0 from repeating the same rules forever in the staged build."""
import os
from pathlib import Path
import shutil

stage = Path(__file__).resolve().parents[1] / "target/gpui-compat"
registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
source = next(registry.glob("index.crates.io-*/syntect-5.3.0"), None)
if source is None:
    raise SystemExit("Fetch syntect 5.3.0 before running the offline build.")
dest = stage / "syntect"
marker = dest / ".ready"
signature = Path(__file__).read_bytes()

if not marker.exists() or marker.read_bytes() != signature:
    marker.unlink(missing_ok=True)
    shutil.copytree(source, dest, dirs_exist_ok=True)
    parser = dest / "src/parsing/parser.rs"
    text = parser.read_text()
    # The library only notices a push and a pop that undo each other without
    # consuming text. Two such "set" rules follow each other as well: the
    # JavaScript syntax does that for "x++ /* note */", and the line never ends.
    for old, new in [
        ("""        let mut non_consuming_push_at = (0, 0);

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
"""),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    parser.write_text(text)
    marker.write_bytes(signature)
with (stage / os.environ.get("NRR_PATCH_CONFIG", "config.toml")).open("a") as config:
    config.write(f'syntect = {{ path = "{dest}" }}\n')
