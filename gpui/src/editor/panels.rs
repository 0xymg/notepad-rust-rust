use super::*;
use input::{Input, InputState, Rope};
use std::{collections::VecDeque, ops::Range};

actions!(rspad, [ToggleClipboardHistory, ToggleCharacterPanel]);

const MAX_ENTRIES: usize = 24;
const MAX_ENTRY_BYTES: usize = 256 * 1024;
const MAX_HISTORY_BYTES: usize = 1024 * 1024;

#[derive(Default)]
struct ClipboardHistory {
    entries: VecDeque<SharedString>,
    bytes: usize,
}

impl Global for ClipboardHistory {}

impl ClipboardHistory {
    fn push(&mut self, text: &str) {
        if text.is_empty() || text.len() > MAX_ENTRY_BYTES {
            return;
        }
        if let Some(position) = self.entries.iter().position(|entry| entry.as_ref() == text) {
            let entry = self.entries.remove(position).unwrap();
            self.entries.push_front(entry);
            return;
        }
        self.bytes += text.len();
        self.entries.push_front(text.to_owned().into());
        while self.entries.len() > MAX_ENTRIES || self.bytes > MAX_HISTORY_BYTES {
            self.bytes -= self.entries.pop_back().unwrap().len();
        }
    }
}

pub(super) fn remember_clipboard(text: &str, cx: &mut App) {
    if !text.is_empty() && text.len() <= MAX_ENTRY_BYTES {
        cx.default_global::<ClipboardHistory>().push(text);
    }
}

fn selection_text(text: &Rope, mut ranges: Vec<Range<usize>>) -> Option<String> {
    ranges.retain(|range| !range.is_empty());
    let length = ranges
        .iter()
        .try_fold(ranges.len().saturating_sub(1), |sum, range| {
            sum.checked_add(range.len())
        })?;
    if length == 0 || length > MAX_ENTRY_BYTES {
        return None;
    }
    ranges.sort_unstable_by_key(|range| range.start);
    let mut copied = String::with_capacity(length);
    for (index, range) in ranges.into_iter().enumerate() {
        if index > 0 {
            copied.push('\n');
        }
        for chunk in text.slice(range).chunks() {
            copied.push_str(chunk);
        }
    }
    Some(copied)
}

enum OpenPanel {
    Clipboard,
    Characters {
        input: Entity<InputState>,
        _input_subscription: Subscription,
    },
}

pub(super) struct Panels {
    open: Option<OpenPanel>,
    _clipboard_subscription: Subscription,
}

impl Panels {
    pub(super) fn new(cx: &mut Context<Pad>) -> Self {
        let _clipboard_subscription = cx.observe_global::<ClipboardHistory>(|pad, cx| {
            if pad.panels.clipboard_visible() {
                cx.notify();
            }
        });
        Self {
            open: None,
            _clipboard_subscription,
        }
    }

    pub(super) fn clipboard_visible(&self) -> bool {
        matches!(self.open, Some(OpenPanel::Clipboard))
    }

    pub(super) fn characters_visible(&self) -> bool {
        matches!(self.open, Some(OpenPanel::Characters { .. }))
    }
}

fn code_point(value: &str) -> Option<char> {
    let value = value.trim();
    let (radix, digits) = if let Some(hex) = value
        .strip_prefix("U+")
        .or_else(|| value.strip_prefix("u+"))
        .or_else(|| value.strip_prefix("0x"))
        .or_else(|| value.strip_prefix("0X"))
    {
        (16, hex)
    } else {
        (10, value)
    };
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_digit(radix)) {
        return None;
    }
    char::from_u32(u32::from_str_radix(digits, radix).ok()?)
}

fn character_label(ch: char) -> String {
    match ch {
        '\x00'..='\x1f' => char::from_u32(0x2400 + ch as u32).unwrap().to_string(),
        ' ' => "␠".into(),
        '\x7f' => "␡".into(),
        '\u{a0}' => "NBSP".into(),
        '\u{ad}' => "SHY".into(),
        ch if ch.is_control() => format!("{:02X}", ch as u32),
        ch => ch.to_string(),
    }
}

fn preview(text: &str) -> String {
    let mut chars = text.chars();
    let mut snippet = String::new();
    for ch in chars.by_ref().take(100) {
        match ch {
            '\n' => snippet.push('↵'),
            '\r' => snippet.push('␍'),
            '\t' => snippet.push('⇥'),
            ch if ch.is_control() => snippet.push_str(&character_label(ch)),
            ch => snippet.push(ch),
        }
    }
    if chars.next().is_some() {
        snippet.push('…');
    }
    snippet
}

fn tool(label: &'static str, colors: chrome::Colors) -> Stateful<Div> {
    div()
        .id(label)
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .rounded_sm()
        .px_1()
        .py_1()
        .hover(move |d| d.bg(rgb(colors.line)))
        .child(label)
}

impl Pad {
    pub(super) fn collect_editor_clipboard(
        &mut self,
        cut: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        cx.propagate();
        let Some(tab) = self
            .tabs
            .iter()
            .find(|t| t.editor.focus_handle(cx).is_focused(w))
        else {
            return;
        };
        let editor = tab.editor.read(cx);
        if !editor.is_copyable() || (cut && (tab.read_only || !editor.is_editable())) {
            return;
        }
        let ranges = editor
            .selections()
            .into_iter()
            .map(|(range, _)| range)
            .collect();
        if let Some(text) = selection_text(editor.text(), ranges) {
            remember_clipboard(&text, cx);
        }
    }

    pub(super) fn toggle_clipboard_history(&mut self, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.panels.open = (!self.panels.clipboard_visible()).then_some(OpenPanel::Clipboard);
        self.frame.dirty = true;
        cx.notify();
    }

    pub(super) fn toggle_character_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.panels.open = if self.panels.characters_visible() {
            None
        } else {
            let input = cx.new(|cx| {
                InputState::new(w, cx).placeholder(i18n::labels(self.settings.prefs.turkish)(
                    "U+1F980 or 129408",
                ))
            });
            let _input_subscription =
                cx.subscribe_in(&input, w, |pad, _, event: &InputEvent, w, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        pad.insert_field_character(w, cx);
                    }
                });
            Some(OpenPanel::Characters {
                input,
                _input_subscription,
            })
        };
        self.frame.dirty = true;
        cx.notify();
    }

    pub(super) fn utility_editable(&self, cx: &App) -> bool {
        !self.panes.comparing()
            && self.tabs.get(self.active).is_some_and(|tab| {
                !tab.read_only
                    && !tab.reading
                    && tab.file.as_ref().and_then(Source::page).is_none()
                    && tab.editor.read(cx).is_editable()
            })
    }

    pub(super) fn insert_utility_text(
        &mut self,
        text: impl Into<SharedString>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.utility_editable(cx) {
            self.status = "Select an editable document to insert text".into();
            cx.notify();
            return;
        }
        self.tabs[self.active].editor.update(cx, |editor, cx| {
            editor.replace(text, w, cx);
            editor.focus(w, cx);
        });
    }

    fn insert_field_character(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(OpenPanel::Characters { input, .. }) = &self.panels.open else {
            return;
        };
        if let Some(ch) = code_point(input.read(cx).value().as_ref()) {
            self.insert_utility_text(ch.to_string(), w, cx);
        } else {
            self.status = "Enter a Unicode code point, such as U+1F980 or 129408".into();
            cx.notify();
        }
    }

    pub(super) fn utility_panel(
        &self,
        colors: chrome::Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let open = self.panels.open.as_ref()?;
        if self.panes.comparing() {
            return None;
        }
        let clipboard = matches!(open, OpenPanel::Clipboard);
        let title = if clipboard {
            "Clipboard History"
        } else {
            "Character Panel"
        };
        let title = tr(title);
        let head = div()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(clipboard, |d| {
                d.child(
                    tool(tr("Clear"), colors)
                        .aria_label(tr("Clear clipboard history"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.set_global(ClipboardHistory::default());
                        })),
                )
            })
            .child(
                tool("×", colors)
                    .aria_label(format!("Close {title}"))
                    .on_click(cx.listener(move |pad, _, w, cx| {
                        if clipboard {
                            pad.toggle_clipboard_history(cx);
                        } else {
                            pad.toggle_character_panel(w, cx);
                        }
                        if let Some(tab) = pad.tabs.get(pad.active) {
                            tab.editor.focus_handle(cx).focus(w, cx);
                        }
                    })),
            );
        let editable = self.utility_editable(cx);
        let body = match open {
            OpenPanel::Clipboard => self.clipboard_panel(colors, editable, cx),
            OpenPanel::Characters { input, .. } => {
                self.characters_panel(input, colors, editable, cx)
            }
        };
        Some(
            div()
                .id("utility-panel")
                .role(Role::Region)
                .aria_label(title)
                .flex()
                .flex_col()
                .flex_shrink_0()
                .min_h_0()
                .w((chrome::viewport(w).width * 0.30).clamp(px(180.), px(270.)))
                .border_l_1()
                .border_color(rgb(colors.line))
                .bg(rgb(colors.soft))
                .child(head)
                .child(body)
                .into_any_element(),
        )
    }

    fn clipboard_panel(
        &self,
        colors: chrome::Colors,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let entries = cx
            .try_global::<ClipboardHistory>()
            .map(|h| h.entries.clone())
            .unwrap_or_default();
        div()
            .id("clipboard-entries")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .bg(rgb(colors.bg))
            .when(entries.is_empty(), |d| {
                d.child(
                    div()
                        .px_2()
                        .py_2()
                        .text_color(rgb(colors.muted))
                        .child(tr("Copy or cut text in the editor to add it here.")),
                )
            })
            .children(entries.into_iter().enumerate().map(|(index, text)| {
                let snippet = preview(&text);
                let selection = text.clone();
                div()
                    .id(("clipboard-entry", index))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(colors.line))
                    .child(div().min_w_0().flex_1().truncate().child(snippet.clone()))
                    .when(editable, |d| {
                        d.on_click(cx.listener(move |p, event: &ClickEvent, w, cx| {
                            if event.click_count() == 2 {
                                p.insert_utility_text(selection.clone(), w, cx);
                            }
                        }))
                        .child(
                            tool(tr("Paste"), colors)
                                .aria_label(format!("Paste {snippet}"))
                                .on_click(cx.listener(move |p, _, w, cx| {
                                    cx.stop_propagation();
                                    p.insert_utility_text(text.clone(), w, cx);
                                })),
                        )
                    })
            }))
            .into_any_element()
    }

    fn characters_panel(
        &self,
        input: &Entity<InputState>,
        colors: chrome::Colors,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let column = |label, width| div().w(px(width)).flex_shrink_0().px_1().child(label);
        let rows = uniform_list(
            "character-entries",
            256,
            cx.processor(move |_, range: Range<usize>, _, cx| {
                range
                    .map(|value| character_row(value as u8, colors, editable, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .w_full();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .bg(rgb(colors.bg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(input).aria_label(tr("Unicode code point"))),
                    )
                    .when(editable, |d| {
                        d.child(
                            tool(tr("Insert"), colors).on_click(
                                cx.listener(|p, _, w, cx| p.insert_field_character(w, cx)),
                            ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .px_1()
                    .py_1()
                    .bg(rgb(colors.soft))
                    .text_color(rgb(colors.muted))
                    .child(column("Dec", 30.))
                    .child(column("Hex", 30.))
                    .child(column(tr("Char"), 40.))
                    .child(column("HTML", 58.)),
            )
            .child(rows)
            .into_any_element()
    }
}

fn character_row(
    value: u8,
    colors: chrome::Colors,
    editable: bool,
    cx: &Context<Pad>,
) -> impl IntoElement + use<> {
    let ch = char::from(value);
    let values = [
        (value.to_string(), value.to_string(), 30.),
        (format!("{value:02X}"), format!("{value:02X}"), 30.),
        (character_label(ch), ch.to_string(), 40.),
        (format!("&#{value};"), format!("&#{value};"), 58.),
    ];
    div()
        .id(("character-row", value as usize))
        .flex()
        .items_center()
        .gap_1()
        .px_1()
        .py_1()
        .children(
            values
                .into_iter()
                .enumerate()
                .map(|(index, (label, text, width))| {
                    div()
                        .id(("character-cell", index))
                        .w(px(width))
                        .flex_shrink_0()
                        .px_1()
                        .rounded_sm()
                        .child(label)
                        .when(editable, |d| {
                            d.role(Role::Button)
                                .aria_label(if index == 2 {
                                    format!("Insert U+{value:04X}")
                                } else {
                                    format!("Insert {text}")
                                })
                                .cursor_pointer()
                                .hover(move |d| d.bg(rgb(colors.line)))
                                .on_click(cx.listener(move |p, _, w, cx| {
                                    p.insert_utility_text(text.clone(), w, cx)
                                }))
                        })
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::{
        ClipboardHistory, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_HISTORY_BYTES, Rope, code_point,
        preview, selection_text,
    };

    #[test]
    fn history_is_deduplicated_in_recency_order_and_bounded() {
        let mut history = ClipboardHistory::default();
        for i in 0..MAX_ENTRIES + 1 {
            history.push(&format!("{i}"));
        }
        assert_eq!(history.entries.len(), MAX_ENTRIES);
        assert_eq!(history.entries.back().unwrap().as_ref(), "1");
        history.push("1");
        assert_eq!(history.entries.front().unwrap().as_ref(), "1");
        history.push(&"x".repeat(MAX_ENTRY_BYTES + 1));
        assert_eq!(history.entries.front().unwrap().as_ref(), "1");
        for ch in ['a', 'b', 'c', 'd', 'e'] {
            history.push(&ch.to_string().repeat(MAX_ENTRY_BYTES));
        }
        assert_eq!(history.bytes, MAX_HISTORY_BYTES);
        assert_eq!(history.entries.len(), 4);
    }

    #[test]
    fn copy_uses_document_order_and_original_endings() {
        let rope = Rope::from("🦀one\r\n café");
        assert_eq!(
            selection_text(&rope, vec![10..15, 5..5, 0..9]).as_deref(),
            Some("🦀one\r\n\ncafé")
        );
        assert_eq!(preview("line\r\nnext\t🦀"), "line␍↵next⇥🦀");
    }

    #[test]
    fn character_input_rejects_non_scalars_and_accepts_astral_values() {
        assert_eq!(code_point("U+1F980"), Some('🦀'));
        assert_eq!(code_point(" 129408 "), Some('🦀'));
        assert_eq!(code_point("0x09"), Some('\t'));
        for bad in ["", "-1", "+77", "0x", "0xD800", "U+110000", "chapter"] {
            assert_eq!(code_point(bad), None);
        }
    }
}
