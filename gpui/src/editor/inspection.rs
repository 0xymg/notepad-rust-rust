//! Selection edits and a read-only snapshot for View → Summary.
use super::*;
use input::{Rope, RopeExt};
use std::ops::Range;
use std::time::SystemTime;
use unicode_segmentation::UnicodeSegmentation;

type Replacement = (Range<usize>, String);

fn masked(
    text: &Rope,
    selections: Vec<(Range<usize>, bool)>,
    bullet: bool,
    legacy: bool,
) -> Result<Vec<Replacement>, &'static str> {
    let mask = match (legacy, bullet) {
        (true, true) => '.',
        (true, false) => '#',
        (false, true) => '●',
        (false, false) => '█',
    };
    let mut ranges: Vec<_> = selections
        .into_iter()
        .map(|(r, _)| r)
        .filter(|r| !r.is_empty())
        .collect();
    ranges.sort_unstable_by_key(|r| r.start);
    if ranges.is_empty() {
        return Err("Select text to redact");
    }
    if ranges.len() > 10_000 || ranges.windows(2).any(|p| p[0].end > p[1].start) {
        return Err("Select up to 10,000 separate ranges");
    }
    let mut bytes = 0;
    ranges
        .into_iter()
        .map(|r| {
            bytes += r.len();
            if bytes > 16 * 1024 * 1024 {
                return Err("Redact up to 16 MiB at a time");
            }
            let replacement = text
                .slice(r.clone())
                .chars()
                .map(|c| match c {
                    '\r' | '\n' => c,
                    _ => mask,
                })
                .collect();
            Ok((r, replacement))
        })
        .collect()
}

#[derive(Debug, PartialEq)]
struct Counts {
    characters: usize,
    words: usize,
    lines: usize,
    bytes: usize,
    selected: usize,
    selected_bytes: usize,
    ranges: usize,
}

fn counts(text: &Rope, selections: Vec<(Range<usize>, bool)>) -> Counts {
    let mut selected = 0;
    let mut selected_bytes = 0;
    let mut ranges = 0;
    for (r, _) in selections {
        if r.is_empty() {
            continue;
        }
        selected += text.byte_to_char_idx(r.end) - text.byte_to_char_idx(r.start);
        selected_bytes += r.len();
        ranges += 1;
    }
    let value = text.to_string();
    Counts {
        characters: value.chars().filter(|c| !matches!(c, '\r' | '\n')).count(),
        words: value.unicode_words().count(),
        lines: text.lines_len(),
        bytes: text.len(),
        selected,
        selected_bytes,
        ranges,
    }
}

fn time(value: std::io::Result<SystemTime>) -> String {
    value
        .ok()
        .and_then(|v| jiff::Timestamp::try_from(v).ok())
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "—".into())
}

fn describe(
    stats: Counts,
    name: String,
    path: Option<PathBuf>,
    encoding: String,
    paged: bool,
    tr: bool,
) -> String {
    let mut rows = Vec::new();
    let mut row = |en: &str, turkish: &str, value: String| {
        rows.push(format!("{}    {value}", if tr { turkish } else { en }))
    };
    if let Some(path) = path {
        row(
            "Full file path",
            "Tam dosya yolu",
            path.display().to_string(),
        );
        if let Ok(meta) = std::fs::metadata(path) {
            row("Created", "Oluşturulma", time(meta.created()));
            row("Modified", "Değiştirilme", time(meta.modified()));
            row("Bytes on disk", "Diskteki bayt", meta.len().to_string());
        }
    } else {
        row("Document", "Belge", name);
    }
    row("Encoding", "Kodlama", encoding);
    if paged {
        row(
            "Scope",
            "Kapsam",
            if tr {
                "Yalnızca yüklü sayfa"
            } else {
                "Loaded page only"
            }
            .into(),
        );
    }
    row(
        "Characters without line endings",
        "Satır sonları hariç karakter",
        stats.characters.to_string(),
    );
    row("Words", "Sözcük", stats.words.to_string());
    row("Lines", "Satır", stats.lines.to_string());
    row(
        "Document length (UTF-8 bytes)",
        "Belge uzunluğu (UTF-8 bayt)",
        stats.bytes.to_string(),
    );
    row(
        "Selected characters",
        "Seçili karakter",
        stats.selected.to_string(),
    );
    row(
        "Selected UTF-8 bytes",
        "Seçili UTF-8 bayt",
        stats.selected_bytes.to_string(),
    );
    row(
        "Selection ranges",
        "Seçim aralığı",
        stats.ranges.to_string(),
    );
    rows.join("\n")
}

impl Pad {
    pub(super) fn redact(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let state = t.editor.read(cx);
        if !self.utility_editable(cx) || t.saving || t.monitor.is_some() || state.is_composing() {
            self.status = "Use an editable document to redact text".into();
        } else {
            let legacy = Encoding::from_label(t.encoding()).is_some_and(Encoding::is_legacy);
            match masked(
                state.text(),
                state.selections(),
                w.modifiers().shift,
                legacy,
            ) {
                Err(msg) => self.status = msg.into(),
                Ok(edits) => {
                    t.editor.update(cx, |state, cx| {
                        state.nrr_replace_ranges(&edits, w, cx);
                        state.focus(w, cx);
                    });
                    self.schedule(cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn summary(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let revision = t.revision;
        let editor = t.editor.clone();
        let state = editor.read(cx);
        let text = state.text().clone();
        let selections = state.selections();
        let title = t.title.clone();
        let path = t.file.as_ref().map(|f| f.path().to_owned());
        let encoding = t.encoding().to_owned();
        let paged = t.file.as_ref().and_then(Source::page).is_some();
        let tr = self.settings.prefs.turkish;
        let job = cx.background_spawn(async move {
            describe(counts(&text, selections), title, path, encoding, paged, tr)
        });
        cx.spawn_in(w, async move |view, cx| {
            let body = job.await;
            let Ok(Some(prompt)) = view.update_in(cx, |p, w, cx| {
                let t = p.tabs.get(p.active)?;
                if t.editor != editor || t.revision != revision {
                    return None;
                }
                let (title, buttons) = if tr {
                    ("Özet", ["Tamam", "Panoya Kopyala"])
                } else {
                    ("Summary", ["OK", "Copy to Clipboard"])
                };
                Some(w.prompt(PromptLevel::Info, title, Some(&body), &buttons, cx))
            }) else {
                return;
            };
            if let Ok(1) = prompt.await {
                let _ = view.update(cx, |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(body))
                });
            }
        })
        .detach();
    }
}

#[cfg(not(target_os = "linux"))]
unsafe extern "C" {
    fn nrr_show_about(version: *const std::ffi::c_char, turkish: i32);
    fn nrr_show_debug(
        version: *const std::ffi::c_char,
        modes: usize,
        encodings: usize,
        syntax: i32,
        turkish: i32,
    );
}

#[cfg(not(target_os = "linux"))]
impl Pad {
    pub(super) fn show_about(&self, _: &mut Window, _: &mut Context<Self>) {
        // AppKit copies the static NUL-terminated version string on the UI thread.
        unsafe {
            nrr_show_about(
                concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast(),
                i32::from(self.settings.prefs.turkish),
            );
        }
    }

    pub(super) fn show_debug_info(&self, _: &mut Window, _: &mut Context<Self>) {
        // Pass build capabilities only. The native sheet copies on explicit request.
        unsafe {
            nrr_show_debug(
                concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast(),
                languages::MODES.len() - 2,
                Encoding::ALL.len(),
                i32::from(cfg!(feature = "syntax")),
                i32::from(self.settings.prefs.turkish),
            );
        }
    }
}

#[cfg(target_os = "linux")]
impl Pad {
    pub(super) fn show_about(&self, w: &mut Window, cx: &mut Context<Self>) {
        linux::about(self.settings.prefs.turkish, w, cx);
    }

    pub(super) fn show_debug_info(&self, w: &mut Window, cx: &mut Context<Self>) {
        linux::debug_info(self.settings.prefs.turkish, w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Counts, Rope, counts, describe, masked};
    #[test]
    fn redaction_handles_disjoint_ranges_crlf_and_legacy_text() {
        let text = Rope::from("a🦀\r\nbc İ");
        let ranges = vec![(10..12, true), (0..8, false)];
        for (bullet, legacy, symbol) in [
            (false, false, '█'),
            (true, false, '●'),
            (false, true, '#'),
            (true, true, '.'),
        ] {
            let edits = masked(&text, ranges.clone(), bullet, legacy).unwrap();
            assert_eq!(
                edits,
                [
                    (0..8, format!("{symbol}{symbol}\r\n{symbol}")),
                    (10..12, symbol.to_string())
                ]
            );
        }
        assert!(masked(&text, vec![(0..0, false)], false, false).is_err());
        assert!(masked(&text, vec![(0..5, false), (1..8, true)], false, false).is_err());
    }
    #[test]
    fn summary_counts_utf8_mixed_endings_and_disjoint_selections() {
        let text = Rope::from("İzmir\r\n🦀 one\n");
        let stats = counts(&text, vec![(0..6, false), (8..12, true), (13..13, false)]);
        assert_eq!(
            stats,
            Counts {
                characters: 10,
                words: 2,
                lines: 3,
                bytes: 17,
                selected: 6,
                selected_bytes: 10,
                ranges: 2
            }
        );
        let page = describe(stats, "demo".into(), None, "UTF-16 LE".into(), true, false);
        assert!(page.contains("Loaded page only") && page.contains("UTF-16 LE"));
        let empty = counts(&Rope::from(""), vec![]);
        assert_eq!((empty.lines, empty.characters, empty.words), (1, 0, 0));
    }
}
