//! Notepad++ Function List files. Keep byte offsets stable when masking comments.
use super::{MAX_SYMBOLS, Symbol, definitions};
use roxmltree::Node;
use rspad::search::{Mode, Query};
use std::ops::Range;

pub(in crate::editor) struct Parser {
    comment: Option<Query>,
    class: Option<Rule>,
    method: Option<Rule>,
    free: Option<Rule>,
    braces: Option<(Query, Query)>,
}
struct Rule {
    main: Query,
    names: Vec<Query>,
    owner: Vec<Query>,
}
fn compile(expr: &str) -> Result<Query, String> {
    Query::new(&expr.replace(r"\Z", r"\z"), Mode::Regex, true, false)
}
fn child<'a, 'b>(n: Node<'a, 'b>, key: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|c| c.has_tag_name(key))
}
fn expressions(n: Node<'_, '_>, tag: &str) -> Result<Vec<Query>, String> {
    let Some(node) = child(n, tag) else {
        return Ok(vec![]);
    };
    let mut list = vec![];
    for part in node.children().filter(Node::is_element) {
        if list.len() >= 12 {
            return Err("Too many name filters".into());
        }
        list.push(compile(
            part.attribute("expr").ok_or("Missing name expression")?,
        )?);
    }
    Ok(list)
}
impl Rule {
    fn new(n: Node<'_, '_>) -> Result<Self, String> {
        let class = n.has_tag_name("classRange");
        let pattern = n.attribute("mainExpr").ok_or("Missing mainExpr")?;
        let main = if class {
            compile(&format!("(?s){pattern}"))?
        } else {
            compile(pattern)?
        };
        Ok(Self {
            main,
            names: expressions(n, if class { "className" } else { "functionName" })?,
            owner: if class {
                vec![]
            } else {
                expressions(n, "className")?
            },
        })
    }
}
fn extract(
    text: &str,
    mut range: Range<usize>,
    chain: &[Query],
) -> Result<Option<(usize, String)>, String> {
    for re in chain {
        let Some(m) = re.step(&text[range.clone()], 0..0, false, false, true, || false)? else {
            return Ok(None);
        };
        range = range.start + m.start..range.start + m.end;
    }
    let raw = &text[range.clone()];
    let name = raw.trim();
    if name.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        range.start + raw.len() - raw.trim_start().len(),
        name.chars().take(256).collect(),
    )))
}

pub(in crate::editor) fn parse(xml: &str) -> Result<Parser, String> {
    // Preserve newlines in multiline regex attributes so (?x) comments end.
    let quoted = regex::Regex::new(
        r#"(?s)(?:mainExpr|commentExpr|expr|openSymbole|closeSymbole)\s*=\s*(?:"[^"]*"|'[^']*')"#,
    )
    .unwrap();
    let xml = quoted.replace_all(xml, |m: &regex::Captures<'_>| {
        m[0].replace("\r\n", "\n").replace('\n', "&#10;")
    });
    let doc = definitions::document(&xml)?;
    let root = child(doc.root_element(), "functionList").ok_or("Missing functionList")?;
    let mut parsers = root.children().filter(|n| n.has_tag_name("parser"));
    let p = parsers.next().ok_or("Missing parser")?;
    if parsers.next().is_some() {
        return Err("Choose one parser per file".into());
    }
    let group = child(p, "classRange");
    let class = group.map(Rule::new).transpose()?;
    let method = group
        .and_then(|g| child(g, "function"))
        .map(Rule::new)
        .transpose()?;
    let free = child(p, "function").map(Rule::new).transpose()?;
    if class.is_none() && free.is_none() {
        return Err("Missing function or classRange".into());
    }
    let braces = if let Some(g) = group {
        match (g.attribute("openSymbole"), g.attribute("closeSymbole")) {
            (Some(a), Some(b)) => Some((compile(a)?, compile(b)?)),
            (None, None) => None,
            _ => return Err("Expected both class delimiters".into()),
        }
    } else {
        None
    };
    Ok(Parser {
        class,
        method,
        free,
        braces,
        comment: p
            .attribute("commentExpr")
            .filter(|s| !s.is_empty())
            .map(compile)
            .transpose()?,
    })
}
struct Group {
    span: Range<usize>,
    path: String,
}
fn parent(groups: &[Group], pos: usize) -> Option<&Group> {
    groups.iter().rev().find(|g| g.span.contains(&pos))
}
impl Parser {
    pub(super) fn symbols(&self, source: &str) -> Result<Vec<Symbol>, String> {
        let mut bytes = source.as_bytes().to_vec();
        if let Some(re) = &self.comment {
            for m in re.matching_ranges(source, 0..source.len(), 65536, || false)? {
                for b in &mut bytes[m] {
                    if !matches!(*b, b'\r' | b'\n') {
                        *b = b' '
                    }
                }
            }
        }
        let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        let matches = |q: &Query, n| q.matching_ranges(text.as_str(), 0..text.len(), n, || false);
        let mut pairs = Vec::new();
        if let Some((a, b)) = &self.braces {
            let opens = matches(a, 65536)?;
            let mut closes = matches(b, 65536)?.into_iter().peekable();
            let mut stack = vec![];
            for open in opens {
                while closes.peek().is_some_and(|c| c.start < open.start) {
                    let end = closes.next().unwrap();
                    if let Some(start) = stack.pop() {
                        pairs.push(start..end.end)
                    }
                }
                stack.push(open.start);
            }
            for (end, start) in closes.zip(stack.into_iter().rev()) {
                pairs.push(start..end.end)
            }
            pairs.sort_by_key(|r| r.start);
        }
        let mut groups = Vec::new();
        let mut out = vec![];
        let mut push = |offset, name, kind| {
            out.push(Symbol {
                name,
                kind,
                offset,
                line: 0,
            })
        };
        if let Some(rule) = &self.class {
            for span in matches(&rule.main, MAX_SYMBOLS)? {
                let Some((offset, name)) = extract(&text, span.clone(), &rule.names)? else {
                    continue;
                };
                let end = if self.braces.is_some() {
                    let Some(block) = pairs.get(pairs.partition_point(|r| r.start < span.start))
                    else {
                        continue;
                    };
                    block.end
                } else {
                    span.end
                };
                let path = parent(&groups, offset)
                    .map_or_else(|| name.clone(), |p| format!("{} › {name}", p.path));
                if path.len() > 1024 {
                    return Err("Class nesting too deep".into());
                }
                groups.push(Group {
                    span: span.start..end,
                    path: path.clone(),
                });
                push(offset, path, "class")
            }
        }
        for (rule, member) in [(&self.method, true), (&self.free, false)] {
            let Some(rule) = rule else { continue };
            for span in matches(&rule.main, MAX_SYMBOLS)? {
                let Some((offset, name)) = extract(&text, span.clone(), &rule.names)? else {
                    continue;
                };
                let group = parent(&groups, offset);
                if member != group.is_some() {
                    continue;
                }
                let name = if let Some(group) = group {
                    format!("{} › {name}", group.path)
                } else if !rule.owner.is_empty()
                    && let Some((_, owner)) = extract(&text, span, &rule.owner)?
                {
                    format!("{owner} › {name}")
                } else {
                    name
                };
                push(offset, name, if member { "method" } else { "function" });
            }
        }
        out.sort_by_key(|s| s.offset);
        out.truncate(MAX_SYMBOLS);
        let (mut previous, mut line) = (0, 1);
        for symbol in &mut out {
            line += source[previous..symbol.offset]
                .bytes()
                .filter(|b| *b == b'\n')
                .count();
            previous = symbol.offset;
            symbol.line = line;
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn upstream_function_files() {
        let Ok(dir) = std::env::var("NRR_REFERENCE") else {
            return;
        };
        for (file, src, expected) in [
            (
                "python",
                "class Book:\n    def read(self):\n        pass\n\ndef main():\n    pass\n",
                "read",
            ),
            ("rust", "// fn decoy()\nfn example() {}", "example"),
        ] {
            let data = std::fs::read_to_string(format!("{dir}/{file}.xml")).unwrap();
            let result = super::parse(&data).unwrap().symbols(src).unwrap();
            assert!(
                result.iter().any(|s| s.name.contains(expected)),
                "{file}: {result:?}"
            );
            assert!(result.iter().all(|s| !s.name.contains("decoy")));
        }
    }
}
