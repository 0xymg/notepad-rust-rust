//! GPUI indexes lines by LF. CR-only files use an LF editing buffer with
//! a per-tab output flag, so line numbers and editor offsets stay usable.
use super::*;

pub(super) fn for_editor(value: String, paged: bool) -> (String, bool) {
    if !paged && value.contains('\r') && !value.contains('\n') {
        (value.replace('\r', "\n"), true)
    } else {
        (value, false)
    }
}

/// Collects a document in pieces, with the same rule as [`for_editor`].
pub(super) struct Builder {
    text: ropey::RopeBuilder,
    len: usize,
    cr: bool,
    lf: bool,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            text: ropey::RopeBuilder::new(),
            len: 0,
            cr: false,
            lf: false,
        }
    }
}

impl Builder {
    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(super) fn push(&mut self, piece: &str) {
        self.len += piece.len();
        self.cr = self.cr || piece.contains('\r');
        self.lf = self.lf || piece.contains('\n');
        self.text.append(piece);
    }

    pub(super) fn finish(self, paged: bool) -> (input::Rope, bool) {
        let text = self.text.finish();
        if paged || !self.cr || self.lf {
            return (text, false);
        }
        // Rare enough to pay for a second pass over the finished rope.
        let mut lines = ropey::RopeBuilder::new();
        for piece in text.chunks() {
            lines.append(&piece.replace('\r', "\n"));
        }
        (lines.finish(), true)
    }
}

impl From<String> for Builder {
    fn from(text: String) -> Self {
        let mut builder = Self::default();
        builder.push(&text);
        builder
    }
}

/// An unsaved document in a recovery file.
impl<'de> serde::Deserialize<'de> for Builder {
    fn deserialize<D: serde::Deserializer<'de>>(draft: D) -> Result<Self, D::Error> {
        let mut builder = Self::default();
        rspad::recovery::draft::read(draft, |piece| builder.push(piece))?;
        Ok(builder)
    }
}

pub(super) fn for_disk(value: String, classic: bool) -> String {
    if classic {
        value.replace("\r\n", "\n").replace('\n', "\r")
    } else {
        value
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Lf,
    Crlf,
    Cr,
}

impl Pad {
    pub(super) fn convert_ending(
        &mut self,
        ending: Ending,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let state = t.editor.read(cx);
        if !self.utility_editable(cx)
            || t.saving
            || t.monitor.is_some()
            || state.is_composing()
            || state.selections().len() != 1
        {
            self.status = "Use one selection in an editable document".into();
            cx.notify();
            return;
        }
        t.editor
            .update(cx, |state, _| state.nrr_set_crlf(ending == Ending::Crlf));
        let classic = ending == Ending::Cr;
        if t.classic_mac != classic {
            let t = &mut self.tabs[self.active];
            t.classic_mac = classic;
            t.editor
                .update(cx, |state, cx| state.nrr_set_classic_mac(classic, cx));
            if let Some(mirror) = self.panes.mirror_for(t.editor.entity_id()) {
                mirror.update(cx, |state, cx| state.nrr_set_classic_mac(classic, cx));
            }
            t.savepoint.altered(&mut t.revision);
            self.frame.dirty = true;
            self.schedule(cx);
            self.status = if classic {
                "Save to write classic Mac CR line endings"
            } else {
                "Classic Mac output disabled"
            }
            .into();
            cx.notify();
        }
        self.transform(
            if ending == Ending::Crlf {
                transform::Op::Crlf
            } else {
                transform::Op::Lf
            },
            w,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Builder, for_disk, for_editor};
    #[test]
    fn classic_mac_round_trips_without_changing_mixed_documents() {
        for value in ["a\rb\r", "🤗\r\rλ", "a\r\nb\n", "a\rb\nc", "\n", ""] {
            let (doc, classic) = for_editor(value.into(), false);
            for size in [1, 2, 100] {
                let mut parts = Builder::default();
                let chars: Vec<char> = value.chars().collect();
                chars
                    .chunks(size)
                    .for_each(|part| parts.push(&part.iter().collect::<String>()));
                let (rope, flag) = parts.finish(false);
                assert_eq!((rope.to_string(), flag), (doc.clone(), classic));
            }
            let (page, flag) = Builder::from(value.to_owned()).finish(true);
            assert_eq!((page.to_string().as_str(), flag), (value, false));
            assert_eq!(classic, value.contains('\r') && !value.contains('\n'));
            assert_eq!(for_disk(doc, classic), value);
            assert_eq!(for_editor(value.into(), true), (value.into(), false));
        }
        assert_eq!(for_disk("a\r\nb\nc\rd".into(), true), "a\rb\rc\rd");
    }

    #[test]
    fn save_copy_reopens_cr_only_bytes_in_each_encoding() {
        use super::{SaveMode, Source};
        let dir = std::env::temp_dir().join(format!("nrr-cr-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for (i, enc) in ["UTF-8", "UTF-16 LE", "GB2312", "TIS-620"]
            .into_iter()
            .enumerate()
        {
            let path = dir.join(format!("{i}.txt"));
            let text = super::input::Rope::from("one\ntwo\n");
            SaveMode::Copy
                .write(Source::new_utf8(&path).unwrap(), &text, true, enc)
                .unwrap();
            let (_, raw) = Source::open_with_hint(&path, enc).unwrap();
            assert_eq!(raw, "one\rtwo\r");
            assert_eq!(for_editor(raw, false), ("one\ntwo\n".into(), true));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
