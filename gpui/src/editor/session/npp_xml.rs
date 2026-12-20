use super::languages;
use roxmltree::Node;
use rspad::encoding::CODE_PAGES;
#[cfg(test)]
use rspad::encoding::Encoding;
use rspad::recovery::{
    Layout,
    portable::{
        MAX_BYTES, MAX_TABS, Opened, Reference, SessionFile, ViewState, read_manifest,
        write_manifest,
    },
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    path::{Path, PathBuf},
};

const VIEW_TAGS: [&str; 2] = ["mainView", "subView"];

pub(super) struct Parsed {
    volumes: Vec<(PathBuf, String)>,
    file: SessionFile,
    skipped: usize,
    clone: Option<ViewState>,
}

impl Parsed {
    pub(super) fn folders(&self) -> Result<Vec<(PathBuf, String)>, String> {
        if self.volumes.is_empty() {
            let common = self.file.common_directory()?;
            return Ok(vec![(common.into(), common.display().to_string())]);
        }
        let mut bases: Vec<(PathBuf, String)> = vec![];
        for (root, label) in &self.volumes {
            let mut paths = self
                .file
                .references()
                .iter()
                .filter(|r| r.path.starts_with(root))
                .filter_map(|r| r.path.parent());
            let Some(mut base) = paths.next() else {
                continue;
            };
            for path in paths {
                while !path.starts_with(base) {
                    base = base.parent().ok_or("Invalid folder")?;
                }
            }
            let suffix = base
                .strip_prefix(root)
                .map_err(|_| "Invalid folder")?
                .to_string_lossy();
            let title = if label == "/" {
                format!("/{suffix}")
            } else {
                format!(r"{}\{}", label, suffix.replace('/', "\\"))
            };
            bases.push((base.into(), title));
        }
        Ok(bases)
    }

    pub(super) fn mapped(
        self,
        existing: HashSet<PathBuf>,
        roots: &[(PathBuf, PathBuf)],
    ) -> Result<(Opened, Option<ViewState>), String> {
        let mut opened = self.file.open_relinked_roots(roots, existing)?;
        opened.skipped += self.skipped;
        Ok((opened, self.clone))
    }

    pub(super) fn open(
        self,
        existing: HashSet<PathBuf>,
        root: Option<&Path>,
    ) -> Result<(Opened, Option<ViewState>), String> {
        if !self.volumes.is_empty() && (root.is_none() || self.volumes.len() != 1) {
            return Err("Choose mappings for this session".into());
        }
        let mut opened = match root {
            Some(root) => self.file.open_relinked(root, existing)?,
            None => self.file.open(existing)?,
        };
        opened.skipped += self.skipped;
        Ok((opened, self.clone))
    }
}

pub(super) fn read(path: &Path, relink: bool) -> Result<Parsed, String> {
    let data = read_manifest(path)?;
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
    if data
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_none_or(|&byte| byte != b'<')
    {
        return Ok(Parsed {
            volumes: vec![],
            file: SessionFile::from_json(data)?,
            clone: None,
            skipped: 0,
        });
    }
    let base = path.parent().ok_or("Session has no parent directory")?;
    let text = std::str::from_utf8(data).map_err(|_| "Session XML must be UTF-8")?;
    if relink {
        parse_relinked(text, base)
    } else {
        parse(text, base)
    }
}

fn path_from_xml(base: &Path, raw: &str) -> Option<PathBuf> {
    if raw.is_empty()
        || raw.starts_with('\\')
        || raw.starts_with("//")
        || raw.as_bytes().get(1) == Some(&b':')
        || raw.contains('\0')
    {
        return None;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Some(path.into());
    }
    Some(base.join(raw.replace('\\', "/")))
}

fn number<T: std::str::FromStr>(node: Node<'_, '_>, name: &str) -> Option<T> {
    node.attribute(name)?.parse().ok()
}

fn lines(node: Node<'_, '_>, name: &str) -> Vec<usize> {
    let mut lines: Vec<_> = node
        .children()
        .filter(|n| n.has_tag_name(name))
        .filter_map(|n| number::<u32>(n, "line").map(|line| line as usize))
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

fn language_id(name: &str) -> Option<String> {
    match name {
        "Normal Text" => return Some(languages::PLAIN.into()),
        "Shell" => return Some("bash".into()),
        "Fortran" => return Some("f90".into()),
        "Assembly" => return Some("asm".into()),
        "Caml" => return Some("ocaml".into()),
        "INI file" => return Some("ini".into()),
        _ => {}
    }
    languages::MODES
        .iter()
        .find(|mode| mode.label.eq_ignore_ascii_case(name) || mode.id.eq_ignore_ascii_case(name))
        .filter(|mode| mode.id != languages::AUTO)
        .map(|mode| mode.id.to_owned())
}

fn read_reference(node: Node<'_, '_>, pane: usize, path: PathBuf) -> Option<Reference> {
    let encoding = number::<i32>(node, "encoding")
        .and_then(|code| CODE_PAGES.iter().find(|(page, _)| code == *page));
    let start = number(node, "startPos").unwrap_or(0);
    let end = number(node, "endPos").unwrap_or(start);
    let yes = |key| node.attribute(key) == Some("yes");
    Some(Reference {
        path,
        hint: match encoding {
            Some((_, codec)) => codec.label(),
            None => node
                .attribute("nrrEncoding")
                .filter(|name| matches!(*name, "ISO-8859-10" | "TIS-620" | "GB2312"))
                .unwrap_or_default(),
        }
        .into(),
        language: node.attribute("lang").and_then(language_id),
        pinned: yes("tabPinned"),
        read_only: yes("userReadOnly"),
        tab_color: number(node, "tabColourId").filter(|color| *color < 5),
        wrap: yes("wordWrap"),
        bookmarks: lines(node, "Mark"),
        view: Some(ViewState {
            pane,
            selection: (start, end),
            first_visible_line: number(node, "firstVisibleLine").unwrap_or(0),
            horizontal_offset: number(node, "xOffset").unwrap_or(0),
            folded_lines: lines(node, "Fold"),
        }),
        ..Reference::default()
    })
}

fn parse(text: &str, base: &Path) -> Result<Parsed, String> {
    parse_paths(text, |raw| path_from_xml(base, raw))
}

// Namespace each volume before deduplicating clones. No synthetic path
// ever gets passed to Source::open without a user-selected destination.
fn parse_relinked(text: &str, base: &Path) -> Result<Parsed, String> {
    let mut volumes: Vec<(PathBuf, String)> = vec![];
    let mut invalid = false;
    let mut parsed = parse_paths(text, |raw| {
        if raw.contains('\0') {
            return None;
        }
        let win = raw.replace('\\', "/");
        let bytes = win.as_bytes();
        let (label, suffix) = if let Some(unc) = win.strip_prefix("//") {
            let (server, rest) = unc.split_once('/')?;
            let (share, suffix) = rest.split_once('/')?;
            if [server, share]
                .iter()
                .any(|s| matches!(*s, "" | "." | ".." | "?") || s.contains(':'))
            {
                return None;
            }
            (format!(r"\\{server}\{share}"), suffix.to_owned())
        } else if bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":/" {
            (win[..2].to_ascii_uppercase(), win[3..].to_string())
        } else {
            let path = path_from_xml(base, raw)?;
            (
                "/".into(),
                path.strip_prefix("/").ok()?.to_str()?.to_owned(),
            )
        };
        if suffix.is_empty()
            || suffix.ends_with('/')
            || suffix.starts_with('/')
            || suffix.split('/').any(|s| matches!(s, ".." | "."))
        {
            invalid = true;
            return None;
        }
        let idx = if let Some(i) = volumes
            .iter()
            .position(|(_, l)| l.eq_ignore_ascii_case(&label))
        {
            i
        } else {
            let i = volumes.len();
            volumes.push((PathBuf::from(format!("/volume-{i}")), label));
            i
        };
        Some(volumes[idx].0.join(suffix))
    })?;
    if invalid {
        return Err("Session contains an invalid relative path".into());
    }
    parsed.volumes = volumes;
    Ok(parsed)
}

fn parse_paths(
    text: &str,
    mut resolve: impl FnMut(&str) -> Option<PathBuf>,
) -> Result<Parsed, String> {
    if text.len() > MAX_BYTES {
        return Err("Session exceeds 4 MiB".into());
    }
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Invalid session XML · {e}"))?;
    let root = doc.root_element();
    let session = root
        .has_tag_name("NotepadPlus")
        .then(|| root.children().find(|n| n.has_tag_name("Session")))
        .flatten()
        .ok_or("Expected a Notepad++ session XML file")?;
    let active_pane = usize::from(number::<u8>(session, "activeView") == Some(1));
    let mut tabs = Vec::<Reference>::new();
    let mut by_path = HashMap::new();
    let mut members = [HashSet::new(), HashSet::new()];
    let mut active = [None, None];
    let mut selected_views = [None, None];
    let mut skipped = 0;
    let mut entries = 0;
    for (pane, tag) in VIEW_TAGS.into_iter().enumerate() {
        let Some(view) = session.children().find(|node| node.has_tag_name(tag)) else {
            continue;
        };
        let selected = number::<usize>(view, "activeIndex").unwrap_or(0);
        for (index, node) in view
            .children()
            .filter(|node| node.has_tag_name("File"))
            .enumerate()
        {
            entries += 1;
            if entries > MAX_TABS * 2 {
                return Err("Too many session entries".into());
            }
            let Some(reference) = node
                .attribute("filename")
                .and_then(&mut resolve)
                .and_then(|path| read_reference(node, pane, path))
            else {
                skipped += 1;
                continue;
            };
            let id = match by_path.get(&reference.path).copied() {
                Some(id) => id,
                None => {
                    let id = tabs.len();
                    by_path.insert(reference.path.clone(), id);
                    tabs.push(reference.clone());
                    id
                }
            };
            members[pane].insert(id);
            if index == selected || active[pane].is_none() {
                active[pane] = Some(id);
                selected_views[pane] = reference.view.clone();
            }
            if pane == active_pane {
                tabs[id] = reference;
            }
        }
    }
    let mut clone = None;
    let layout = match active {
        [Some(left), Some(right)] if left == right => {
            clone = selected_views[1 - active_pane].take();
            Some(Layout::Clone {
                active_right: active_pane == 1,
                cursor: (0, 0),
                scroll_y: 0.,
            })
        }
        [Some(left), Some(right)] => Some(Layout::Split { left, right }),
        _ => None,
    };
    if tabs.is_empty() {
        return Err("Session has no local file references. Use File → Relink Session for Windows drive paths.".into());
    }
    let mut file = SessionFile::from_references(
        active[active_pane].or(active[1 - active_pane]).unwrap_or(0),
        layout,
        tabs,
    )?;
    if layout.is_some() {
        for id in 0..file.references().len() {
            if members[1].contains(&id) {
                file.groups.right.push(id);
                if members[0].contains(&id) {
                    file.groups.shared.push(id);
                }
            }
        }
    }
    Ok(Parsed {
        volumes: vec![],
        file,
        skipped,
        clone,
    })
}

fn escape(value: &str) -> Result<String, String> {
    let mut escaped = String::new();
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\n' => escaped.push_str("&#10;"),
            '\r' => escaped.push_str("&#13;"),
            '\t' => escaped.push_str("&#9;"),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {
                return Err("Unsupported filename or language".into());
            }
            _ => escaped.push(ch),
        }
    }
    Ok(escaped)
}

fn encode(file: &SessionFile, clone: Option<&ViewState>) -> Result<String, String> {
    let references = file.references();
    let mut panes = [Vec::new(), Vec::new()];
    let mut selected = [0, 0];
    let active = file.active;
    let active_pane = match file.layout {
        Some(Layout::Split { right, .. }) => usize::from(active == right),
        Some(Layout::Clone { active_right, .. }) => usize::from(active_right),
        None => references[active]
            .view
            .as_ref()
            .map_or(0, |view| view.pane.min(1)),
    };
    for (index, reference) in references.iter().enumerate() {
        let mut pane = reference.view.as_ref().map_or(0, |view| view.pane.min(1));
        let visible = match file.layout {
            Some(Layout::Split { left, .. }) if index == left => {
                pane = 0;
                true
            }
            Some(Layout::Split { right, .. }) if index == right => {
                pane = 1;
                true
            }
            _ if index == active => {
                pane = active_pane;
                true
            }
            _ => false,
        };
        if visible {
            selected[pane] = panes[pane].len();
        }
        panes[pane].push((reference, reference.view.as_ref()));
        if index == active
            && let Some(view) = clone
        {
            selected[1 - pane] = panes[1 - pane].len();
            panes[1 - pane].push((reference, Some(view)));
        } else if file.groups.shared.contains(&index) {
            panes[1 - pane].push((reference, reference.view.as_ref()));
        }
    }
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<NotepadPlus>\n  <Session activeView=\"{active_pane}\">\n"
    );
    for (pane, entries) in panes.into_iter().enumerate() {
        let tag = VIEW_TAGS[pane];
        writeln!(xml, "    <{tag} activeIndex=\"{}\">", selected[pane]).unwrap();
        for (reference, view) in entries {
            let path = escape(reference.path.to_str().ok_or("Unsupported filename")?)?;
            let lang = match reference.language.as_deref() {
                Some(languages::PLAIN) => "Normal Text",
                Some("bash") => "Shell",
                Some("f90") => "Fortran",
                Some("asm") => "Assembly",
                Some("ocaml") => "Caml",
                Some("ini") => "INI file",
                Some(id) => languages::MODES
                    .iter()
                    .find(|mode| mode.id == id)
                    .map_or(id, |mode| mode.label),
                None => "Normal Text",
            };
            let lang = escape(lang)?;
            let encoding = CODE_PAGES
                .iter()
                .find(|(_, encoding)| reference.hint == encoding.label())
                .map_or(-1, |(page, _)| *page);
            // Windows-874 and CP936 are supersets, not exact aliases.
            let extra_encoding = match reference.hint.as_str() {
                name @ ("ISO-8859-10" | "TIS-620" | "GB2312") => {
                    format!(r#" nrrEncoding="{name}""#)
                }
                _ => String::new(),
            };
            let yes = |value| if value { "yes" } else { "no" };
            let (start, end) = view.map_or((0, 0), |view| view.selection);
            let line = view.map_or(0, |view| view.first_visible_line);
            let x = view.map_or(0, |view| view.horizontal_offset);
            let color = reference.tab_color.map_or(-1, i32::from);
            writeln!(xml, "      <File filename=\"{path}\" lang=\"{lang}\" encoding=\"{encoding}\"{extra_encoding} userReadOnly=\"{}\" tabPinned=\"{}\" wordWrap=\"{}\" tabColourId=\"{color}\" startPos=\"{start}\" endPos=\"{end}\" firstVisibleLine=\"{line}\" xOffset=\"{x}\" selMode=\"0\" backupFilePath=\"\">", yes(reference.read_only), yes(reference.pinned), yes(reference.wrap)).unwrap();
            for line in &reference.bookmarks {
                writeln!(xml, "        <Mark line=\"{line}\" />").unwrap();
            }
            if let Some(view) = view {
                for line in &view.folded_lines {
                    writeln!(xml, "        <Fold line=\"{line}\" />").unwrap();
                }
            }
            xml.push_str("      </File>\n");
            if xml.len() > MAX_BYTES {
                return Err("Session exceeds 4 MiB".into());
            }
        }
        writeln!(xml, "    </{tag}>").unwrap();
    }
    xml.push_str("  </Session>\n</NotepadPlus>\n");
    Ok(xml)
}

pub(super) fn save(
    file: &SessionFile,
    clone: Option<&ViewState>,
    path: &Path,
) -> Result<(), String> {
    write_manifest(path, encode(file, clone)?.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_relink_uses_one_project_root_and_preserves_clones() {
        let xml = r#"<NotepadPlus><Session activeView="1"><mainView activeIndex="0">
            <File filename="c:\work\data\src\app.rs" lang="Rust"/><File filename="C:\work\data\notes.txt"/>
            </mainView><subView activeIndex="0"><File filename="C:/work/data/src/app.rs" startPos="3" endPos="7"/></subView>
            </Session></NotepadPlus>"#;
        let base = Path::new("/tmp");
        assert!(parse(xml, base).is_err());
        let parsed = parse_relinked(xml, base).unwrap();
        assert_eq!(parsed.folders().unwrap()[0].1, r"C:\work\data");
        assert_eq!(parsed.file.references().len(), 2);
        assert_eq!(
            parsed.file.references()[0].view.as_ref().unwrap().selection,
            (3, 7)
        );
        assert!(matches!(
            parsed.file.layout,
            Some(Layout::Clone {
                active_right: true,
                ..
            })
        ));
        assert!(parse_relinked(&xml.replace(r"C:\work", r"D:\work"), base).is_ok());
        assert!(parse_relinked(&xml.replace("notes.txt", r"..\notes.txt"), base).is_err());
    }

    #[test]
    fn multiple_drives_unc_and_partial_relink_preserve_tab_ids() {
        use std::fs;
        let xml = r#"<NotepadPlus><Session activeView="1"><mainView activeIndex="2">
          <File filename="C:\work\same.txt"/><File filename="D:\work\same.txt"/>
          <File filename="\\nas\Share\src\same.txt" startPos="1" endPos="2"/>
          </mainView><subView activeIndex="0"><File filename="//NAS/share/src/same.txt" startPos="3" endPos="4"><Mark line="1"/><Fold line="2"/></File></subView></Session></NotepadPlus>"#;
        let base = std::env::temp_dir().join(format!("nrr-drives-{}", std::process::id()));
        let parsed = parse_relinked(xml, &base).unwrap();
        let dirs = parsed.folders().unwrap();
        assert_eq!(
            dirs.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>(),
            [r"C:\work", r"D:\work", r"\\nas\Share\src"]
        );
        let roots: Vec<_> = dirs
            .into_iter()
            .enumerate()
            .map(|(i, (old, _))| {
                let new = base.join(i.to_string());
                fs::create_dir_all(&new).unwrap();
                fs::write(new.join("same.txt"), format!("file{i}\nsecond\nthird\n")).unwrap();
                (old, new)
            })
            .collect();
        let (all, clone) = parsed.mapped(Default::default(), &roots).unwrap();
        assert_eq!(all.records.len(), 3);
        assert!(
            all.records
                .iter()
                .enumerate()
                .all(|(i, r)| r.2.starts_with(&format!("file{i}")))
        );
        assert_eq!(clone.unwrap().selection, (1, 2));
        assert_eq!(all.views[&2].selection, (3, 4));
        assert_eq!(all.views[&2].folded_lines, [2]);
        assert_eq!(all.records[2].1.bookmarks, [1]);
        assert!(matches!(
            all.layout,
            Some(Layout::Clone {
                active_right: true,
                ..
            })
        ));
        fs::remove_dir_all(&roots[1].1).unwrap();
        let (partial, _) = parse_relinked(xml, &base)
            .unwrap()
            .mapped(Default::default(), &roots[1..])
            .unwrap();
        assert_eq!(
            (partial.active, partial.skipped, partial.records[0].0),
            (2, 2, 2)
        );
        assert!(parse_relinked(&xml.replace("src", ".."), &base).is_err());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn relink_xml_opens_only_the_chosen_copy_and_keeps_source_intact() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("nrr-relink-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), "let a = 1;").unwrap();
        let path = dir.join("session.xml");
        let xml = r#"<NotepadPlus><Session activeView="0"><mainView activeIndex="1">
            <File filename="C:\old\missing.txt"/>
            <File filename="C:\old\src\lib.rs" startPos="4" endPos="5" userReadOnly="yes"><Mark line="0"/></File>
            </mainView></Session></NotepadPlus>"#;
        fs::write(&path, xml).unwrap();
        let parsed = super::read(&path, true).unwrap();
        let (opened, _) = parsed.open(Default::default(), Some(&dir)).unwrap();
        assert_eq!(
            (opened.skipped, opened.active, opened.records.len()),
            (1, 1, 1)
        );
        assert_eq!(opened.views[&1].selection, (4, 5));
        assert_eq!(opened.records[0].2, "let a = 1;");
        assert!(opened.records[0].1.read_only);
        assert_eq!(opened.records[0].1.bookmarks, [0]);
        assert_eq!(fs::read_to_string(path).unwrap(), xml);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn language_aliases_survive_upgrade() {
        for (old, id) in [
            ("Fortran", "f90"),
            ("Assembly", "asm"),
            ("Caml", "ocaml"),
            ("INI file", "ini"),
        ] {
            assert_eq!(language_id(old).as_deref(), Some(id));
            assert!(languages::mode(id).is_some());
        }
    }

    #[test]
    fn all_legacy_session_code_pages_round_trip() {
        for &encoding in Encoding::ALL.iter().filter(|e| e.is_legacy()) {
            let attrs = if matches!(
                encoding,
                Encoding::Iso8859_10 | Encoding::Tis620 | Encoding::Gb2312
            ) {
                format!(r#"encoding="-1" nrrEncoding="{}""#, encoding.label())
            } else {
                let code = CODE_PAGES
                    .iter()
                    .find(|(_, value)| *value == encoding)
                    .unwrap()
                    .0;
                format!(r#"encoding="{code}""#)
            };
            let source = format!(
                r#"<NotepadPlus><Session activeView="0"><mainView activeIndex="0"><File filename="/sample.txt" {attrs} /></mainView><subView activeIndex="0"/></Session></NotepadPlus>"#
            );
            let session = parse(&source, Path::new("/")).unwrap();
            let output = encode(&session.file, None).unwrap();
            assert!(output.contains(&attrs), "{encoding:?}");
        }
    }

    #[test]
    fn background_clone_keeps_its_group_in_xml() {
        let xml = r#"<NotepadPlus><Session activeView="1">
            <mainView activeIndex="1"><File filename="/one"/><File filename="/two"/></mainView>
            <subView activeIndex="0"><File filename="/three"/><File filename="/one"/></subView>
        </Session></NotepadPlus>"#;
        let base = Path::new("/");
        let file = parse(xml, base).unwrap().file;
        assert_eq!(file.groups.shared, [0]);
        assert_eq!(file.groups.right, [0, 2]);
        let reopened = parse(&encode(&file, None).unwrap(), base).unwrap().file;
        assert_eq!(reopened.layout, file.layout);
        assert_eq!(reopened.active, file.active);
        assert_eq!(reopened.groups, file.groups);
    }

    #[test]
    fn round_trip_split_paths_marks_folds_and_view_state() {
        let source = r#"<?xml version="1.0" encoding="UTF-8"?>
<NotepadPlus><Session activeView="1">
  <mainView activeIndex="1">
    <File filename="C:\Windows\missing.txt" backupFilePath="/ignored/private-draft" />
    <File filename="dir\İ &amp; &quot;left&quot;.rs" lang="Rust" startPos="12" endPos="3" xOffset="48"
          firstVisibleLine="30" tabPinned="yes" tabColourId="2" wordWrap="yes">
      <Mark line="8" /><Fold line="7" /><Fold line="37" />
    </File>
  </mainView>
  <subView activeIndex="0">
    <File filename="/else/right.txt" encoding="1252" lang="Normal Text" userReadOnly="yes">
      <Mark line="4" /><Mark line="4" />
    </File>
  </subView>
</Session></NotepadPlus>"#;
        let base = Path::new("/workspace");
        let parsed = parse(source, base).unwrap();
        assert_eq!(parsed.skipped, 1);
        assert_eq!(parsed.file.active, 1);
        assert_eq!(
            parsed.file.layout,
            Some(Layout::Split { left: 0, right: 1 })
        );
        let exported = encode(&parsed.file, None).unwrap();
        assert!(!exported.contains("private-draft"));
        let round_trip = parse(&exported, base).unwrap();
        assert_eq!(round_trip.file.active, 1);
        assert_eq!(round_trip.file.layout, parsed.file.layout);
        let [left, right] = round_trip.file.references() else {
            panic!("expected two local files")
        };
        assert_eq!(left.path, base.join("dir/İ & \"left\".rs"));
        assert_eq!(left.language.as_deref(), Some("rust"));
        assert!(left.pinned && left.wrap);
        assert_eq!(left.tab_color, Some(2));
        assert_eq!(left.bookmarks, [8]);
        assert_eq!(
            left.view,
            Some(ViewState {
                pane: 0,
                selection: (12, 3),
                first_visible_line: 30,
                horizontal_offset: 48,
                folded_lines: vec![7, 37],
            })
        );
        assert!(right.read_only);
        assert_eq!(right.hint, "Windows-1252");
        assert_eq!(right.bookmarks, [4]);
    }

    #[test]
    fn clone_keeps_each_viewport_and_active_side() {
        let xml = r#"<NotepadPlus><Session activeView="1">
<mainView activeIndex="0"><File filename="shared.txt" startPos="1" endPos="2"><Fold line="8"/></File></mainView>
<subView activeIndex="0"><File filename="shared.txt" startPos="9" endPos="10"/></subView>
</Session></NotepadPlus>"#;
        let parsed = parse(xml, Path::new("/example")).unwrap();
        let encoded = encode(&parsed.file, parsed.clone.as_ref()).unwrap();
        let output = parse(&encoded, Path::new("/example")).unwrap();
        assert_eq!(output.file.references().len(), 1);
        assert_eq!(
            output.file.layout,
            Some(Layout::Clone {
                active_right: true,
                cursor: (0, 0),
                scroll_y: 0.
            })
        );
        assert_eq!(
            output.file.references()[0].view.as_ref().unwrap().selection,
            (9, 10)
        );
        let other = output.clone.unwrap();
        assert_eq!(other.selection, (1, 2));
        assert_eq!(other.folded_lines, [8]);
    }

    #[test]
    fn refuses_project_xml_and_document_types() {
        assert!(
            parse(
                "<NotepadPlus><Project name=\"x\"/></NotepadPlus>",
                Path::new("/tmp")
            )
            .is_err()
        );
        assert!(parse("<!DOCTYPE NotepadPlus [<!ENTITY file SYSTEM 'file:///etc/passwd'>]><NotepadPlus><Session/></NotepadPlus>", Path::new("/tmp")).is_err());
    }
}
