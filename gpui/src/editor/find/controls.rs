//! Modeless Find controls. History lives only on the app's UI thread and
//! survives closing the dialog, including searches in the results window.
use super::*;
use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use std::cell::RefCell;

const HISTORY_LIMIT: usize = 20;
const ENTRY_BYTES: usize = 8192;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    Find,
    Replace,
    Filters,
    Directory,
}

#[derive(Default)]
struct History([Vec<String>; 4]);

impl History {
    fn remember(&mut self, field: Field, value: &str) {
        if value.is_empty() || value.len() > ENTRY_BYTES {
            return;
        }
        let items = &mut self.0[field as usize];
        items.retain(|entry| entry != value);
        items.insert(0, value.to_owned());
        items.truncate(HISTORY_LIMIT);
    }
}

thread_local! {
    static HISTORY: RefCell<History> = RefCell::default();
}

impl Field {
    pub(super) fn remember(self, value: &str) {
        HISTORY.with_borrow_mut(|history| history.remember(self, value))
    }

    fn label(self) -> &'static str {
        match self {
            Self::Find => "Find history",
            Self::Replace => "Replace history",
            Self::Filters => "Filter history",
            Self::Directory => "Directory history",
        }
    }

    pub(super) fn input(self, panel: &Panel) -> &Entity<InputState> {
        match self {
            Self::Find => &panel.needle,
            Self::Replace => &panel.replacement,
            Self::Filters => &panel.filters,
            Self::Directory => &panel.folder,
        }
    }

    pub(super) fn combo(
        self,
        input: Input,
        tr: fn(&'static str) -> &'static str,
        cx: &Context<Pad>,
    ) -> Div {
        let pad = cx.weak_entity();
        let label = tr(self.label());
        let trigger = Button::new(self.label())
            .ghost()
            .xsmall()
            .compact()
            .label("▾")
            .accessibility_label(label)
            .tooltip(label)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let items = HISTORY.with_borrow(|h| h.0[self as usize].clone());
                let mut menu = menu
                    .min_w(px(184.))
                    .max_w(px(380.))
                    .max_h(px(240.))
                    .scrollable(true);
                if items.is_empty() {
                    return menu.label(tr("No history"));
                }
                for value in items {
                    let pad = pad.clone();
                    let preview = preview(&value);
                    menu = menu.item(PopupMenuItem::new(preview).on_click(move |_, w, cx| {
                        let _ = pad.update(cx, |pad, cx| {
                            if let Some(panel) = &mut pad.find {
                                panel.reset();
                                self.input(panel).update(cx, |field, cx| {
                                    field.set_value(value.clone(), w, cx);
                                    field.focus(w, cx);
                                    field.select_all(w, cx);
                                });
                                cx.notify();
                            }
                        });
                    }));
                }
                menu.separator()
                    .item(
                        PopupMenuItem::new(tr("Clear history")).on_click(move |_, _, _| {
                            HISTORY.with_borrow_mut(|h| h.0[self as usize].clear());
                        }),
                    )
            });
        div()
            .flex()
            .items_center()
            .child(div().min_w_0().flex_1().child(input))
            .child(trigger)
    }
}

fn preview(value: &str) -> String {
    let mut chars = value.chars();
    let mut prefix = chars
        .by_ref()
        .take(64)
        .collect::<String>()
        .replace('\t', "⇥");
    if chars.next().is_some() {
        prefix.push('…');
    }
    prefix
}

#[derive(Clone, Copy)]
pub(super) enum Transfer {
    Swap,
    ToReplace,
    ToFind,
}

impl Transfer {
    fn values<T>(self, find: T, replace: T) -> (Option<T>, Option<T>) {
        match self {
            Self::Swap => (Some(replace), Some(find)),
            Self::ToReplace => (None, Some(find)),
            Self::ToFind => (Some(replace), None),
        }
    }

    fn apply(self, pad: &mut Pad, w: &mut Window, cx: &mut Context<Pad>) {
        let Some(panel) = &mut pad.find else { return };
        panel.reset();
        let (find, replace) = self.values(
            panel.needle.read(cx).value(),
            panel.replacement.read(cx).value(),
        );
        for (field, value) in [(&panel.needle, find), (&panel.replacement, replace)] {
            if let Some(value) = value {
                field.update(cx, |input, cx| input.set_value(value, w, cx));
            }
        }
        cx.notify();
    }

    pub(super) fn buttons(tr: fn(&'static str) -> &'static str, cx: &Context<Pad>) -> Div {
        let pad = cx.weak_entity();
        let swap = tr("Swap Find with Replace");
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(
                Button::new("swap-fields")
                    .xsmall()
                    .compact()
                    .accessibility_label(swap)
                    .tooltip(swap)
                    .label("⇅")
                    .on_click(cx.listener(|pad, _, w, cx| Self::Swap.apply(pad, w, cx))),
            )
            .child(
                Button::new("copy-fields")
                    .xsmall()
                    .compact()
                    .accessibility_label(tr("Transfer search text"))
                    .label("▾")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                        for (action, label) in [
                            (Self::Swap, swap),
                            (Self::ToReplace, tr("Copy Find to Replace")),
                            (Self::ToFind, tr("Copy Replace to Find")),
                        ] {
                            let pad = pad.clone();
                            menu =
                                menu.item(PopupMenuItem::new(label).on_click(move |_, w, cx| {
                                    let _ = pad.update(cx, |p, cx| action.apply(p, w, cx));
                                }));
                        }
                        menu
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ENTRY_BYTES, Field, HISTORY_LIMIT, History, Transfer, preview};
    #[test]
    fn history_is_deduplicated_bounded_and_separated_by_field() {
        let mut h = History::default();
        for i in 0..=HISTORY_LIMIT {
            h.remember(Field::Find, &i.to_string());
        }
        h.remember(Field::Replace, "1");
        h.remember(Field::Find, "2");
        h.remember(Field::Find, "");
        h.remember(Field::Find, &"X".repeat(ENTRY_BYTES + 1));
        assert_eq!(h.0[0].len(), HISTORY_LIMIT);
        assert_eq!(h.0[0][0], "2");
        assert!(!h.0[0].iter().any(|v| v == "0"));
        assert_eq!(h.0[0].iter().filter(|v| v.as_str() == "2").count(), 1);
        assert_eq!(h.0[1], ["1"]);
        assert!(h.0[2].is_empty());
        assert_eq!(preview(&"🦀".repeat(70)), format!("{}…", "🦀".repeat(64)));
        assert_eq!(preview("\t"), "⇥");
    }

    #[test]
    fn transfer_preserves_empty_replacements_and_captures() {
        assert_eq!(Transfer::Swap.values("ab", ""), (Some(""), Some("ab")));
        assert_eq!(
            Transfer::ToReplace.values("($0)", "x"),
            (None, Some("($0)"))
        );
        assert_eq!(Transfer::ToFind.values("", "$1"), (Some("$1"), None));
    }
}
