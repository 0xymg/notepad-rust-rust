use super::*;
use chrome::Hint as _;
use input::{Input, InputState};
use languages::{AUTO, PLAIN, choices, mode};

use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu},
};

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
pub(super) struct SetLanguage(pub SharedString);

pub(super) fn language_menu(selected: &str, defs: &[UserLanguage]) -> Menu {
    let mut entries = vec![
        MenuItem::action("Search Languages…", ChooseLanguage),
        MenuItem::Separator,
    ];
    let entry = |item: &languages::Mode| {
        MenuItem::action(item.label, SetLanguage(item.id.into())).checked(item.id == selected)
    };
    entries.extend(languages::MODES[..2].iter().map(entry));
    entries.push(MenuItem::Separator);
    for (name, modes) in languages::groups() {
        entries.push(MenuItem::submenu(
            Menu::new(name).items(modes.iter().map(entry)),
        ));
    }
    entries.push(MenuItem::Separator);
    entries.push(MenuItem::action("Define your language…", DefineLanguage));
    entries.extend([
        MenuItem::action("Import completion API XML…", definitions::Import::Api),
        MenuItem::action("Import Function List XML…", definitions::Import::Functions),
        MenuItem::action("Reset language imports…", definitions::Import::Reset),
    ]);
    if !defs.is_empty() {
        entries.push(MenuItem::submenu(Menu::new("User Defined").items(
            defs.iter().map(|d| {
                let id = udl::id(d);
                MenuItem::action(d.name.clone(), SetLanguage(id.clone()))
                    .checked(id.as_ref() == selected)
            }),
        )));
    }
    Menu::new("Language")
        .items(entries)
        .disabled(!cfg!(feature = "syntax"))
}

fn list(
    mut menu: PopupMenu,
    selected: SharedString,
    owner: &WeakEntity<Pad>,
    focus: FocusHandle,
    w: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let tr = i18n::labels(
        owner
            .upgrade()
            .is_some_and(|p| p.read(cx).settings.prefs.turkish),
    );
    menu = menu
        .action_context(focus.clone())
        .min_w(px(210.))
        .menu(tr("Search Languages…"), Box::new(ChooseLanguage))
        .separator();
    let add = |m: PopupMenu, item: &languages::Mode| {
        m.menu_with_check(
            tr(item.label),
            selected.as_ref() == item.id,
            Box::new(SetLanguage(item.id.into())),
        )
    };
    menu = languages::MODES[..2].iter().fold(menu, add).separator();
    for (name, modes) in languages::groups() {
        let target = focus.clone();
        let selected = selected.clone();
        menu = menu.submenu(name, w, cx, move |sub, _, _| {
            modes.iter().fold(
                sub.action_context(target.clone()).scrollable(true),
                |m, item| {
                    m.menu_with_check(
                        item.label,
                        selected.as_ref() == item.id,
                        Box::new(SetLanguage(item.id.into())),
                    )
                },
            )
        });
    }
    menu = menu
        .separator()
        .menu(tr("Define your language…"), Box::new(DefineLanguage))
        .menu(
            tr("Import completion API XML…"),
            Box::new(definitions::Import::Api),
        )
        .menu(
            tr("Import Function List XML…"),
            Box::new(definitions::Import::Functions),
        )
        .menu(
            tr("Reset language imports…"),
            Box::new(definitions::Import::Reset),
        );
    // Snapshot user-defined languages when the menu opens, not on every frame.
    if let Some(pad) = owner.upgrade()
        && !pad.read(cx).definitions.is_empty()
    {
        let defs: Vec<_> = pad
            .read(cx)
            .definitions
            .iter()
            .map(|d| (d.name.clone(), udl::id(d)))
            .collect();
        menu = menu.submenu(tr("User Defined"), w, cx, move |sub, _, _| {
            defs.iter().fold(
                sub.action_context(focus.clone()).scrollable(true),
                |m, (name, id)| {
                    m.menu_with_check(
                        name.clone(),
                        selected == *id,
                        Box::new(SetLanguage(id.clone())),
                    )
                },
            )
        });
    }
    menu
}

fn language_title(language: &str, compact: bool, manual: bool) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let limit = if compact { 10 } else { 22 };
    let mut title = match language.grapheme_indices(true).nth(limit) {
        Some((end, _)) => format!("{}…", &language[..end]),
        None => language.to_owned(),
    };
    if manual {
        title.push_str(" •");
    }
    title
}

pub(super) fn language_button(
    tab: &Tab,
    language: SharedString,
    compact: bool,
    cx: &Context<Pad>,
) -> AnyElement {
    let title = language_title(&language, compact, tab.manual_language.is_some());
    if !cfg!(feature = "syntax") || tab.file.as_ref().and_then(Source::page).is_some() {
        return div().flex_shrink_0().px_2().child(title).into_any_element();
    }
    let focus = tab.editor.focus_handle(cx);
    let secondary = focus.clone();
    let selected = tab.manual_language.clone().unwrap_or_else(|| AUTO.into());
    let owner = cx.weak_entity();
    let secondary_owner = owner.clone();
    let secondary_id = selected.clone();
    div()
        .id("status-language")
        .hint(language)
        .px_1()
        .flex_shrink_0()
        .child(
            Button::new("language-list")
                .ghost()
                .xsmall()
                .compact()
                .text_color(rgb(chrome::Colors::current(cx).muted))
                .accessibility_label(title.clone())
                .child(div().text_size(px(11.)).child(title))
                .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, w, cx| {
                    list(menu, selected.clone(), &owner, focus.clone(), w, cx)
                }),
        )
        .context_menu(move |menu, w, cx| {
            list(
                menu,
                secondary_id.clone(),
                &secondary_owner,
                secondary.clone(),
                w,
                cx,
            )
        })
        .into_any_element()
}

pub(super) struct Picker {
    field: Entity<InputState>,
    _subscription: Subscription,
}

impl Tab {
    pub(super) fn refresh_language(
        &self,
        defs: &[UserLanguage],
        prefs: rspad::recovery::preferences::Preferences,
        force: bool,
        cx: &mut App,
    ) {
        let state = self.editor.read(cx);
        let header = state
            .text()
            .chars()
            .take(languages::HEADER_LIMIT + 1)
            .collect::<String>();
        let paged = self.file.as_ref().and_then(Source::page).is_some();
        let id = udl::resolve(
            defs,
            self.file.as_ref().map(Source::path),
            &header,
            self.manual_language.as_deref(),
            paged || (prefs.limit_syntax && prefs.restrict(state.text().len())),
        );
        let changed = force || state.language_name() != id;
        self.editor.update(cx, |s, cx| {
            completion::configure(
                s,
                &id,
                defs,
                prefs,
                paged,
                self.file.as_ref().map(Source::path),
            );
            if changed {
                s.dismiss_lsp_overlays(cx);
                #[cfg(feature = "syntax")]
                s.set_highlighter_factory(lexical::for_language(defs, &id), cx);
                s.set_tab_size(settings::tab_size(&prefs, &id), cx);
                s.set_highlighter(id, cx)
            }
        });
    }
}

impl Pad {
    pub(super) fn toggle_language(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.picker.is_some() {
            return self.close_tools(w, cx);
        }
        if !cfg!(feature = "syntax")
            || self.panes.comparing()
            || self.tabs[self.active]
                .file
                .as_ref()
                .and_then(Source::page)
                .is_some()
        {
            self.status =
                "Syntax highlighting requires an editable tab and the syntax build".into();
            cx.notify();
            return;
        }
        self.dismiss_tools();
        self.library.close();
        self.close_search(cx);
        let field = cx.new(|cx| {
            InputState::new(w, cx).placeholder(i18n::labels(self.settings.prefs.turkish)(
                "Language, extension or file name",
            ))
        });
        let sub = cx.subscribe_in(&field, w, |p, f, event: &InputEvent, w, cx| match event {
            InputEvent::PressEnter { .. } => {
                let query = f.read(cx).value();
                if let Some((id, _)) = search(&p.definitions, &query).first() {
                    p.choose_language(id, w, cx);
                }
            }
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        field.focus_handle(cx).focus(w, cx);
        self.picker = Some(Picker {
            field,
            _subscription: sub,
        });
        cx.notify();
    }

    pub(super) fn choose_language(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !cfg!(feature = "syntax") || self.panes.comparing() {
            return;
        }
        let t = &mut self.tabs[self.active];
        if t.file.as_ref().and_then(Source::page).is_none() {
            t.manual_language = (id != AUTO).then(|| id.to_owned().into());
            t.refresh_language(&self.definitions, self.settings.prefs, false, cx);
            self.frame.dirty = true;
            self.schedule(cx);
        }
        self.close_tools(w, cx);
    }

    pub(super) fn language_panel(
        &self,
        soft: u32,
        line: u32,
        ink: u32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let picker = self.picker.as_ref()?;
        let current = &self.tabs[self.active];
        let selected = current.manual_language.as_deref().unwrap_or(AUTO);
        let query = picker.field.read(cx).value();
        let modes = search(&self.definitions, &query);
        let empty = modes.is_empty();
        let panel = deferred(
            div()
                .absolute()
                .top(px(if self.settings.prefs.toolbar {
                    68.
                } else {
                    34.
                }))
                .right(px(24.))
                .w(px(272.))
                .occlude()
                .on_mouse_down_out(cx.listener(|p, _, _, cx| {
                    p.picker = None;
                    cx.notify();
                }))
                .rounded_lg()
                .shadow_lg()
                .border_1()
                .border_color(rgb(line))
                .bg(rgb(soft))
                .flex()
                .flex_col()
                .p_2()
                .gap_1()
                .child(Input::new(&picker.field).aria_label(i18n::labels(
                    self.settings.prefs.turkish,
                )(
                    "Language, extension or file name"
                )))
                .child(
                    div()
                        .id("language-results")
                        .max_h(px(190.))
                        .overflow_y_scroll()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .when(empty, |s| {
                                    s.child(div().px_2().py_2().child(i18n::labels(
                                        self.settings.prefs.turkish,
                                    )(
                                        "No matching language"
                                    )))
                                })
                                .children(modes.into_iter().enumerate().map(|(i, item)| {
                                    let (id, label) = item;
                                    let checked = selected == id.as_ref();
                                    div()
                                        .id(id.clone())
                                        .role(Role::Button)
                                        .aria_label(label.clone())
                                        .cursor_pointer()
                                        .rounded_md()
                                        .px_2()
                                        .py_1()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .text_color(rgb(ink))
                                        .when(i == 0, |s| s.bg(rgb(line)))
                                        .hover(move |s| s.bg(rgb(line)))
                                        .child(label)
                                        .when(checked, |s| s.child("✓"))
                                        .on_click(cx.listener(move |p, _, w, cx| {
                                            p.choose_language(&id, w, cx)
                                        }))
                                })),
                        ),
                ),
        );
        Some(panel)
    }
}

fn search(defs: &[UserLanguage], query: &str) -> Vec<(SharedString, SharedString)> {
    let q = query.trim().to_lowercase();
    let mut list = choices(query)
        .into_iter()
        .map(|m| (m.id.into(), m.label.into()))
        .collect::<Vec<_>>();
    for def in defs {
        let name = def.name.to_lowercase();
        let exact = name == q
            || def
                .extensions
                .split_whitespace()
                .any(|e| q.trim_start_matches('.') == e || q.ends_with(&format!(".{e}")));
        if exact || name.contains(&q) {
            let item = (udl::id(def), def.name.clone().into());
            if exact {
                list.insert(0, item)
            } else {
                list.push(item)
            }
        }
    }
    list
}

pub(super) fn label(name: &str, turkish: bool) -> SharedString {
    if let Some(name) = name.strip_prefix("udl:") {
        return name.to_owned().into();
    }
    let item = mode(name).unwrap_or_else(|| mode(PLAIN).unwrap());
    if matches!(item.id, PLAIN | languages::AUTO) {
        i18n::labels(turkish)(item.label).into()
    } else {
        item.label.into()
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuItem, SetLanguage, language_menu, languages};
    #[test]
    fn compact_language_title_keeps_grapheme_clusters() {
        assert_eq!(
            super::language_title("123456789👩‍💻X", true, true),
            "123456789👩‍💻… •"
        );
        assert_eq!(
            super::language_title("123456789👩‍💻", true, false),
            "123456789👩‍💻"
        );
        assert_eq!(super::language_title("Rust", false, true), "Rust •");
    }
    #[test]
    fn dropdown_tracks_the_selected_mode_and_offers_every_grammar() {
        for selected in languages::MODES {
            let menu = language_menu(selected.id, &[]);
            let mut ids = Vec::new();
            for entry in menu.items.into_iter().flat_map(|item| match item {
                MenuItem::Submenu(menu) => menu.items,
                item => vec![item],
            }) {
                if let MenuItem::Action {
                    action, checked, ..
                } = entry
                    && let Some(language) = action.as_any().downcast_ref::<SetLanguage>()
                {
                    assert_eq!(checked, language.0.as_ref() == selected.id);
                    ids.push(language.0.clone());
                }
            }
            assert!(
                ids.iter()
                    .map(|id| id.as_ref())
                    .eq(languages::MODES.iter().map(|m| m.id))
            );
        }
    }
}
