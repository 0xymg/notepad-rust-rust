//! Resolve result rows from the revision that produced them, never from a preview.
use super::{
    refine::{Contents, snapshot},
    *,
};
use std::fmt::Write;

const LIMIT: usize = 16 * 1024 * 1024;
const TOO_LARGE: &str = "Results exceed 16 MiB. Select fewer lines.";
const STALE: &str = "Results changed. Run the original search again.";

fn groups(rows: &[Row]) -> impl Iterator<Item = &[Row]> {
    rows.chunk_by(|a, b| a.target == b.target)
}

// A line may extend beyond both edges of the page containing the match.
// Only read adjacent pages until a terminator or the output budget is reached.
fn paged_line(source: &Source, hit: &Hit, budget: usize) -> Result<String, String> {
    if !hit.disk_offsets || Some(source.stamp()) != hit.stamp.as_deref() {
        return Err(STALE.into());
    }
    let mut at = hit.clone();
    at.range.end = at.range.start;
    let m = source.read_match(&at)?;
    let (left, right) = m.text.split_at(m.range.start);
    let mut line = left.rsplit('\n').next().unwrap().to_owned();
    line.push_str(right.split('\n').next().unwrap());
    complete_line(
        &m.source,
        line,
        !left.contains('\n'),
        !right.contains('\n'),
        budget,
    )
}

fn complete_line(
    source: &Source,
    mut line: String,
    prefix: bool,
    suffix: bool,
    budget: usize,
) -> Result<String, String> {
    let page = source.page().ok_or(STALE)?;
    // Adjacent disk pages may still contain the old version of a staged edit.
    if source.pending_ranges() > 0
        && ((prefix && source.can_go_back()) || (suffix && source.can_go_forward()))
    {
        return Err("Save pending edits before copying a line across ranges".into());
    }
    if prefix && page.index > 0 {
        let mut len = line.len();
        let mut before = vec![line];
        for i in (0..page.index).rev() {
            let (_, text) = source.read_page(i)?;
            let chunk = text.rsplit('\n').next().unwrap();
            len += chunk.len();
            if len > budget {
                return Err(TOO_LARGE.into());
            }
            before.push(chunk.to_string());
            if chunk.len() != text.len() {
                break;
            }
        }
        line = before.into_iter().rev().collect();
    }
    if suffix {
        let mut next = page.index + page.extra_pages + 1;
        if let Some(end) = source.editing_window_end() {
            if end < page.size {
                let tail = source.read_offset(end)?;
                let rest = &tail.text[tail.range.start..];
                let chunk = rest.split('\n').next().unwrap();
                line.push_str(chunk);
                next = if chunk.len() == rest.len() {
                    tail.source.page().ok_or(STALE)?.index + 1
                } else {
                    page.count
                };
            } else {
                next = page.count;
            }
        }
        for i in next..page.count {
            if line.len() > budget + 1 {
                return Err(TOO_LARGE.into());
            }
            let (_, text) = source.read_page(i)?;
            let chunk = text.split('\n').next().unwrap();
            line.push_str(chunk);
            if chunk.len() != text.len() {
                break;
            }
        }
    }
    if line.ends_with('\r') {
        line.pop();
    }
    if line.len() > budget {
        return Err(TOO_LARGE.into());
    }
    Ok(line)
}

pub(super) fn format_rows(
    rows: &[Row],
    sources: Vec<Contents>,
    plain: bool,
) -> Result<String, String> {
    let mut out = String::new();
    for (group, source) in groups(rows).zip(sources) {
        let first = &group[0];
        let contents = if matches!(source, Contents::Disk) {
            let Target::Disk(path) = &first.target else {
                return Err(STALE.into());
            };
            let (file, text) = Source::open_with_hint(
                path,
                first
                    .hit
                    .encoding_hint
                    .map(Encoding::label)
                    .unwrap_or_default(),
            )?;
            if first.hit.stamp.as_deref() != Some(file.stamp()) {
                return Err(STALE.into());
            }
            if file.page().is_some() {
                Contents::Paged(file)
            } else {
                Contents::Buffer(input::Rope::from(text.as_str()))
            }
        } else {
            source
        };
        let mut last = None;
        let mut line = String::new();
        for row in group {
            let n = row.hit.line;
            if last != Some(n) {
                let budget = LIMIT.saturating_sub(out.len() + 1);
                line = match &contents {
                    Contents::Buffer(text) | Contents::Window(text, _) => {
                        let index = n.checked_sub(1).ok_or(STALE)?;
                        if index >= text.lines_len() {
                            return Err(STALE.into());
                        }
                        let slice = text.slice_line(index);
                        if slice.len() > budget + 1 {
                            return Err(TOO_LARGE.into());
                        }
                        if let Contents::Window(_, file) = &contents {
                            complete_line(
                                file,
                                slice.to_string(),
                                index == 0,
                                index + 1 == text.lines_len(),
                                budget,
                            )?
                        } else {
                            let mut text = slice.to_string();
                            if text.ends_with('\r') {
                                text.pop();
                            }
                            text
                        }
                    }
                    Contents::Paged(file) => paged_line(file, &row.hit, budget)?,
                    Contents::Disk => unreachable!(),
                };
                last = Some(n)
            } else if plain {
                continue;
            }
            if !plain {
                write!(out, "{}:{n}: ", row.label).unwrap();
            }
            if out.len() + line.len() + 1 > LIMIT {
                return Err(TOO_LARGE.into());
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    Ok(out)
}

impl Pad {
    pub(super) fn copy_results(&mut self, rows: Vec<Row>, plain: bool, cx: &mut Context<Self>) {
        self.result_copy = None;
        if rows.is_empty() {
            return;
        }
        let sources = groups(&rows)
            .map(|g| snapshot(&g[0], &self.tabs, cx))
            .collect::<Result<Vec<_>, _>>();
        let sources = match sources {
            Ok(v) => v,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let task = cx.background_spawn(async move {
            let output = format_rows(&rows, sources, plain);
            (rows, output)
        });
        self.status = "Copying results…".into();
        self.result_copy = Some(cx.spawn(async move |view, cx| {
            let (rows, output) = task.await;
            let _ = view.update(cx, |p, cx| {
                p.status = match output {
                    Err(e) => e,
                    Ok(_) if groups(&rows).any(|g| snapshot(&g[0], &p.tabs, cx).is_err()) => {
                        STALE.into()
                    }
                    Ok(text) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        "Results copied".into()
                    }
                };
                cx.notify()
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::hit, Contents, Source, format_rows, input};
    #[test]
    fn unsaved_copy_keeps_spaces_and_deduplicates_plain_lines() {
        let mut row = hit("a");
        row.hit.line = 2;
        let rows = [row.clone(), row];
        let source = || {
            vec![Contents::Buffer(input::Rope::from(
                "a\r\n\t crab 🦀  \r\nc",
            ))]
        };
        assert_eq!(
            format_rows(&rows, source(), true).unwrap(),
            "\t crab 🦀  \n"
        );
        assert_eq!(
            format_rows(&rows, source(), false).unwrap(),
            "file.txt:2: \t crab 🦀  \n".repeat(2)
        );
    }

    #[test]
    fn copying_across_pending_ranges_never_uses_stale_disk_text() {
        let path = std::env::temp_dir().join(format!("nrr-copy-draft-{}.txt", std::process::id()));
        let mut f = std::fs::File::create(&path).unwrap();
        std::io::Write::write_all(&mut f, &vec![b'x'; 512 * 1024]).unwrap();
        f.set_len(129 << 20).unwrap();
        drop(f);
        let source = Source::open_editor(&path).unwrap().0;
        let (first, _, _) = source.edit_large_file().unwrap();
        let next = first
            .move_edit_window("updated", rspad::document::EditJump::Next)
            .unwrap()
            .unwrap()
            .source;
        std::fs::remove_file(path).unwrap();
        let copy = |prefix| super::complete_line(&next, "row".into(), prefix, false, 120);
        assert_eq!(copy(false).unwrap(), "row");
        assert!(copy(true).unwrap_err().starts_with("Save pending edits"));
    }

    #[test]
    fn utf16_copy_spans_both_page_edges() {
        let path = std::env::temp_dir().join(format!("nrr-page-copy-{}.txt", std::process::id()));
        let left = "🦀".repeat(40000);
        let line = format!("{left}needle{}", "ü".repeat(90000));
        let data = format!("\u{feff}a\r\n{line}\r\nend")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        std::fs::write(&path, data).unwrap();
        let (file, _) = Source::open_editor(&path).unwrap();
        assert!(file.page().is_some());
        let mut row = hit(path.to_str().unwrap());
        row.hit.stamp = Some(file.stamp().into());
        row.hit.disk_offsets = true;
        row.hit.line = 2;
        row.hit.range = 160008..160020;
        assert!(super::paged_line(&file, &row.hit, 120).is_err());
        let page = file.read_offset(160008).unwrap();
        let rope = input::Rope::from(page.text.as_str());
        let mut local = row.clone();
        local.hit.line = 1;
        local.hit.disk_offsets = false;
        let window = Contents::Window(rope, page.source);
        assert_eq!(
            format_rows(&[local], vec![window], true).unwrap(),
            format!("{line}\n")
        );
        let text = format_rows(&[row], vec![Contents::Paged(file)], true).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(text.len(), line.len() + 1);
        assert_eq!(text, format!("{line}\n"));
    }
}
