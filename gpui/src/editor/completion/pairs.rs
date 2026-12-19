use super::*;
use input::{AutoClosingPair, Input, InputState, SyntaxContext};

const PAIRS: [&str; 5] = ["( )", "[ ]", "{ }", "\" \"", "' '"];
const TAGS: u8 = 32;
type Custom = [[char; 2]; 3];
type Closer = fn(&Rope, usize) -> Option<String>;

fn decode(values: [[String; 2]; 3]) -> Option<Custom> {
    let mut pairs = [['\0'; 2]; 3];
    for (i, [left, right]) in values.into_iter().enumerate() {
        if left.is_empty() && right.is_empty() {
            continue;
        }
        let one = |s: &str| {
            let mut chars = s.chars();
            let ch = chars.next()?;
            (!ch.is_control() && !ch.is_whitespace() && chars.next().is_none()).then_some(ch)
        };
        let open = one(&left)?;
        if PAIRS.iter().any(|label| label.starts_with(open))
            || open == '>'
            || pairs[..i].iter().any(|p| p[0] == open)
        {
            return None;
        }
        pairs[i] = [open, one(&right)?];
    }
    Some(pairs)
}

fn configured(id: &str, prefs: Preferences) -> Option<Vec<AutoClosingPair>> {
    // Preserve the component's normal plain-text and JSON exceptions.
    let mask = prefs.auto_pairs & 31;
    if mask == 31 && prefs.custom_pairs == [['\0'; 2]; 3] {
        return None;
    }
    let mut rules = Vec::new();
    let mut add = |a: char, b: char| {
        rules.push(
            AutoClosingPair::new(a.to_string(), b.to_string())
                .not_in([SyntaxContext::String, SyntaxContext::Comment]),
        )
    };
    for (index, label) in PAIRS.iter().enumerate() {
        if mask & (1 << index) == 0 || id == "text" || (id == "json" && matches!(index, 0 | 4)) {
            continue;
        }
        add(label.chars().next().unwrap(), label.chars().last().unwrap());
    }
    for [open, close] in prefs.custom_pairs {
        if [open, close]
            .iter()
            .any(|c| c.is_control() || c.is_whitespace())
            || open == '>'
            || PAIRS.iter().any(|label| label.starts_with(open))
        {
            continue;
        }
        add(open, close);
    }
    Some(rules)
}

pub(super) fn install(editor: &mut EditorState, id: &str, prefs: Preferences, paged: bool) {
    let closer: Option<Closer> = if paged || prefs.auto_pairs & TAGS == 0 {
        None
    } else {
        match id {
            "html" => Some(close_tag::<true>),
            "xml" => Some(close_tag::<false>),
            _ => None,
        }
    };
    editor.nrr_set_pairs(configured(id, prefs), closer);
}

fn close_tag<const HTML: bool>(text: &Rope, offset: usize) -> Option<String> {
    if offset > text.len() || !text.is_char_boundary(offset) {
        return None;
    }
    // Scan a bounded prefix only on a directly typed '>'. Never flatten the document.
    let mut start = offset.saturating_sub(64 * 1024);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let mut prefix = text.slice(start..offset).to_string();
    prefix.push('>');
    let name = tags::completed_tag(&prefix, HTML)?;
    let closer = format!("</{name}>");
    let mut end = (offset + 512).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let suffix = text.slice(offset..end).to_string();
    if suffix.starts_with('>') {
        return None;
    }
    let after = suffix.trim_start();
    if let Some(head) = after.get(..closer.len())
        && (head == closer || HTML && head.eq_ignore_ascii_case(&closer))
    {
        return None;
    }
    Some(closer)
}

pub(in crate::editor) struct PairFields {
    inputs: [[Entity<InputState>; 2]; 3],
    original: Custom,
    message: &'static str,
}

impl Pad {
    pub(in crate::editor) fn open_pairs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let original = self.settings.prefs.custom_pairs;
        let inputs = original.map(|pair| {
            pair.map(|value| {
                let initial = if value == '\0' {
                    String::new()
                } else {
                    value.to_string()
                };
                cx.new(|cx| {
                    InputState::new(w, cx)
                        .default_value(initial)
                        .validate(|s, _| s.chars().count() <= 1)
                })
            })
        });
        self.settings.pair_fields = Some(PairFields {
            inputs,
            original,
            message: "",
        });
    }

    fn save_pairs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.settings.pair_fields.as_mut() else {
            return;
        };
        let values = form
            .inputs
            .each_ref()
            .map(|row| row.each_ref().map(|item| item.read(cx).value().to_string()));
        cx.notify();
        if self.settings.prefs.custom_pairs != form.original {
            form.message = "Pairs changed in another window. Reopen this page.";
            return;
        }
        let Some(next) = decode(values) else {
            form.message = "Enter two visible characters per pair. Use a unique opener.";
            return;
        };
        form.original = next;
        form.message = "Pairs applied.";
        self.change_settings(Change::CustomPairs(next), w, cx);
    }

    pub(in crate::editor) fn pair_panel(
        &self,
        c: chrome::Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(form) = &self.settings.pair_fields else {
            return div().into_any_element();
        };
        let prefs = self.settings.prefs;
        let tr = i18n::labels(prefs.turkish);
        let check = |title: &'static str, bit: u8| {
            let active = prefs.auto_pairs & bit != 0;
            div()
                .id(title)
                .role(Role::Button)
                .aria_selected(active)
                .aria_label(tr(title))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1()
                .py_1()
                .child(
                    div()
                        .size(px(15.))
                        .rounded_sm()
                        .border_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_color(rgb(if active { c.ink } else { c.muted }))
                        .when(active, |s| {
                            s.bg(rgb(c.ink)).text_color(rgb(c.bg)).child("✓")
                        }),
                )
                .child(tr(title))
                .on_click(cx.listener(move |p, _, w, cx| {
                    p.change_settings(Change::AutoPairs(p.settings.prefs.auto_pairs ^ bit), w, cx)
                }))
        };
        let rows = form.inputs.iter().enumerate().map(|(i, fields)| {
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(150.))
                        .child(format!("{} {}", tr("Matched pair"), i + 1)),
                )
                .children(
                    fields
                        .iter()
                        .zip(["Opener", "Closer"])
                        .map(|(field, label)| {
                            div()
                                .w(px(72.))
                                .child(Input::new(field).aria_label(tr(label)))
                        }),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_shrink_0()
            .border_1()
            .border_color(rgb(c.line))
            .rounded_md()
            .px_3()
            .py_2()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(c.muted))
                    .child(tr("Auto-Insert")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .children(
                        PAIRS
                            .iter()
                            .enumerate()
                            .map(|(i, label)| check(label, 1 << i)),
                    )
                    .child(check("HTML/XML close tag", TAGS)),
            )
            .child(div().child(tr("Built-in pairs follow the document language.")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(150.)))
                    .children(["Opener", "Closer"].map(|label| div().w(px(72.)).child(tr(label)))),
            )
            .children(rows)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .id("apply-custom-pairs")
                            .role(Role::Button)
                            .aria_label(tr("Apply pairs"))
                            .cursor_pointer()
                            .flex_shrink_0()
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .border_1()
                            .border_color(rgb(c.line))
                            .hover(move |s| s.bg(rgb(c.soft)))
                            .child(tr("Apply pairs"))
                            .on_click(cx.listener(|p, _, w, cx| p.save_pairs(w, cx))),
                    )
                    .child(tr(form.message)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Preferences, Rope, close_tag, configured, decode};
    #[test]
    fn valid_pairs_and_language_defaults() {
        let mut prefs = Preferences::default();
        assert!(configured("python", prefs).is_none());
        let make = |left: &str, right: &str| {
            [
                [left.into(), right.into()],
                ["«".into(), "»".into()],
                Default::default(),
            ]
        };
        for bad in [
            ("", "x"),
            ("a", ""),
            ("«", "y"),
            ("(", "z"),
            ("ab", "c"),
            (">", ">"),
            (" ", "!"),
        ] {
            assert!(decode(make(bad.0, bad.1)).is_none());
        }
        prefs.custom_pairs = decode(make("🦀", "🪸")).unwrap();
        assert_eq!(configured("text", prefs).unwrap().len(), 2);
        assert_eq!(configured("json", prefs).unwrap().len(), 5);
        assert_eq!(configured("rust", prefs).unwrap().len(), 7);
        prefs.auto_pairs = 0;
        assert_eq!(configured("rust", prefs).unwrap().len(), 2);
    }
    #[test]
    fn markup_pairing_requires_real_opener() {
        let html = |s: &str| close_tag::<true>(&Rope::from(s), s.len());
        assert_eq!(html("🦀 <main data-text='>'").as_deref(), Some("</main>"));
        assert_eq!(
            close_tag::<false>(&Rope::from("<ns:öz"), 7).as_deref(),
            Some("</ns:öz>")
        );
        for s in [
            "<!-- <b",
            "<![CDATA[<b",
            "<script> <div",
            "<style> <a",
            "</main",
            "<img",
            "<BR",
            "<x/",
            "<?xml",
            "<x title='a",
            "text >",
        ] {
            assert_eq!(html(s), None, "{s}");
        }
        assert_eq!(close_tag::<true>(&Rope::from("<p</P>"), 2), None);
        assert_eq!(
            close_tag::<false>(&Rope::from("<p</P>"), 2).as_deref(),
            Some("</p>")
        );
        assert_eq!(
            close_tag::<false>(&Rope::from("<img"), 4).as_deref(),
            Some("</img>")
        );
    }
}
