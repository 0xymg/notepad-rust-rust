use super::{Item, PathBuf, Source, Workspace, tree};
use std::path::Path;
use tree::{MAX_DEPTH, MAX_ITEMS, group};

const MAX_XML: usize = 4 * 1024 * 1024;

fn resolve(base: &Path, raw: &str) -> PathBuf {
    // Keep Windows drive and UNC paths verbatim until the user relinks them.
    if raw.starts_with("\\\\") || raw.starts_with("//") || raw.as_bytes().get(1) == Some(&b':') {
        return PathBuf::from(raw);
    }
    base.join(raw.replace('\\', "/"))
}

fn parse(text: &str, base: &Path) -> Result<Vec<Item>, String> {
    if text.len() > MAX_XML {
        return Err("Workspace XML exceeds 4 MiB".into());
    }
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Invalid workspace XML · {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("NotepadPlus") {
        return Err("Expected a NotepadPlus workspace".into());
    }
    fn read(
        node: roxmltree::Node<'_, '_>,
        base: &Path,
        depth: usize,
        budget: &mut usize,
    ) -> Result<Vec<Item>, String> {
        let mut items = Vec::new();
        for child in node.children().filter(|c| c.is_element()) {
            if depth > MAX_DEPTH || *budget == 0 {
                return Err("Workspace is too large or deeply nested".into());
            }
            *budget -= 1;
            let name = child
                .attribute("name")
                .filter(|s| !s.trim().is_empty())
                .ok_or("Missing workspace item name")?;
            let item = match (depth, child.tag_name().name()) {
                (1, "Project") | (2.., "Folder") => {
                    group(name, read(child, base, depth + 1, budget)?)
                }
                (2.., "File") if !child.children().any(|c| c.is_element()) => {
                    Item::File(resolve(base, name))
                }
                _ => return Err("Unexpected workspace element".into()),
            };
            items.push(item);
        }
        Ok(items)
    }
    let mut budget = MAX_ITEMS;
    let items = read(root, base, 1, &mut budget)?;
    if items.is_empty()
        && root
            .children()
            .any(|c| c.is_text() && !c.text().unwrap_or("").trim().is_empty())
    {
        return Err("Invalid workspace content".into());
    }
    Ok(items)
}

fn escape(name: &str) -> Result<String, String> {
    if name.trim().is_empty()
        || name
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\u{fffe}' | '\u{ffff}'))
    {
        return Err("Unsupported workspace name".into());
    }
    Ok(name
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;"))
}

fn encode(items: &[Item], base: &Path) -> Result<String, String> {
    use std::fmt::Write;
    fn write_items(
        items: &[Item],
        base: &Path,
        out: &mut String,
        depth: usize,
    ) -> Result<(), String> {
        let indent = "  ".repeat(depth);
        for item in items {
            match item {
                Item::Group { name, items } => {
                    let tag = if depth == 1 { "Project" } else { "Folder" };
                    writeln!(out, "{indent}<{tag} name=\"{}\">", escape(name)?).unwrap();
                    write_items(items, base, out, depth + 1)?;
                    writeln!(out, "{indent}</{tag}>").unwrap();
                }
                Item::File(path) => {
                    let name = path
                        .strip_prefix(base)
                        .unwrap_or(path)
                        .to_str()
                        .ok_or("Unsupported filename")?;
                    writeln!(out, "{indent}<File name=\"{}\" />", escape(name)?).unwrap();
                }
                Item::Directory(_) => return Err("Import linked folders before saving".into()),
            }
            if out.len() > MAX_XML - 32 {
                return Err("Workspace XML exceeds 4 MiB".into());
            }
        }
        Ok(())
    }
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<NotepadPlus>\n");
    write_items(items, base, &mut out, 1)?;
    out.push_str("</NotepadPlus>\n");
    Ok(out)
}

pub(super) fn load(path: PathBuf) -> Result<Workspace, String> {
    let meta = path.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_XML as u64 {
        return Err("Choose a workspace XML file up to 4 MiB".into());
    }
    let (source, text) = Source::open(&path)?;
    let items = parse(
        &text,
        source.path().parent().ok_or("Missing parent folder")?,
    )?;
    Ok(Workspace {
        source: Some(source),
        items,
        dirty: false,
    })
}

pub(super) fn save(mut source: Source, items: &[Item]) -> Result<Source, String> {
    let mut items = items.to_vec();
    let mut budget = MAX_ITEMS.saturating_sub(tree::count(&items));
    tree::expand(&mut items, 1, &mut budget)?;
    let text = encode(
        &items,
        source.path().parent().ok_or("Missing parent folder")?,
    )?;
    source.save_as_encoding(&text, "UTF-8")?;
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn bundled_workspace_resolves_all_six_files() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/examples/workspace.xml");
        let workspace = load(path).unwrap();
        let mut files = vec![];
        let mut dirs = vec![];
        tree::collect(&workspace.items, &mut files, &mut dirs);
        assert!(dirs.is_empty());
        assert_eq!(files.len(), 6);
        assert!(files.iter().all(|p| p.is_file()));
    }

    #[test]
    fn nested_workspace_unicode_and_windows_paths_round_trip() {
        let base = Path::new("/Users/test/Workspace");
        let text = r#"<NotepadPlus><Project name="A &amp; B">
            <Folder name="İstanbul &quot;🦀&quot;"><File name="src\my &amp; file.rs"/></Folder>
            <File name="C:\code\log.txt"/><File name="\\host\share\two.txt"/>
            <File name="../test.rs"/>
            </Project><Project name="Second"/></NotepadPlus>"#;
        let items = parse(text, base).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            tree::get(&items, &[0, 0, 0]),
            Some(&Item::File(base.join("src/my & file.rs")))
        );
        let out = encode(&items, base).unwrap();
        assert!(out.contains("src/my &amp; file.rs"));
        assert!(out.contains(r#"C:\code\log.txt"#));
        assert!(out.contains(r#"\\host\share\two.txt"#));
        assert_eq!(parse(&out, base).unwrap(), items);
    }

    #[test]
    fn malformed_wrong_and_deep_workspaces_fail() {
        for xml in [
            "<session/>",
            "<NotepadPlus><Project/></NotepadPlus>",
            "<NotepadPlus><File name='a'/></NotepadPlus>",
            "<NotepadPlus><Project name='A'><Unknown/></Project></NotepadPlus>",
            "<!DOCTYPE a [<!ENTITY x 'test'>]><NotepadPlus><Project name='&x;'/></NotepadPlus>",
        ] {
            assert!(parse(xml, Path::new("/")).is_err());
        }
        let xml = format!(
            "<NotepadPlus><Project name='A'>{}{}</Project></NotepadPlus>",
            "<Folder name='x'>".repeat(MAX_DEPTH),
            "</Folder>".repeat(MAX_DEPTH)
        );
        assert!(parse(&xml, Path::new("/")).is_err());
    }

    #[test]
    fn workspace_io_checks_external_changes_and_exports_live_directories() {
        let root = std::env::temp_dir().join(format!(
            "rspad-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let data = root.join("src");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("a.rs"), "data").unwrap();
        fs::write(data.join(".hidden"), "hidden").unwrap();
        symlink(&data, data.join("link")).unwrap();
        let w = tree::migrate(vec![data.clone()]);
        assert_eq!(
            tree::get(&w.items, &[0, 0]),
            Some(&Item::Directory(data.clone()))
        );
        let path = root.join("test.xml");
        save(Source::new_utf8(&path).unwrap(), &w.items).unwrap();
        let restored = load(path.clone()).unwrap();
        assert_eq!(tree::count(&restored.items), 3);
        assert_eq!(
            tree::get(&restored.items, &[0, 0, 0]),
            Some(&Item::File(data.join("a.rs")))
        );
        fs::write(&path, "changed by another app").unwrap();
        assert!(save(restored.source.unwrap(), &restored.items).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "changed by another app");
        assert_eq!(fs::read_to_string(data.join("a.rs")).unwrap(), "data");
        fs::remove_dir_all(root).unwrap();
    }
}
