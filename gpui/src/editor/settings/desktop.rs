use super::*;
use Item::*;
use rspad::recovery::preferences::desktop::{EDITOR, TABS};

pub(in crate::editor) fn command_label(item: Item) -> &'static str {
    match item {
        Undo => "Undo",
        Redo => "Redo",
        Cut => "Cut",
        Copy => "Copy",
        Paste => "Paste",
        SelectAll => "Select All",
        Upper => "Uppercase",
        Lower => "Lowercase",
        Random => "Random Case",
        Search => "Search on Internet",
        Pin => "Pin Tab",
        Item::NewWindow => "Move Tab to New Window",
        OtherWindow => "Move Tab to Other Window…",
        Move => "Move to Other View",
        Clone => "Clone to Other View",
        Color => "Tab Color",
        Close => "Close",
    }
}
pub(in crate::editor) fn editor_action(
    item: Item,
    locked: bool,
    selected: bool,
) -> Option<(Box<dyn Action>, bool)> {
    Some(match item {
        Undo => (Box::new(input::Undo), locked),
        Redo => (Box::new(input::Redo), locked),
        Cut => (Box::new(input::Cut), locked || !selected),
        Copy => (Box::new(input::Copy), !selected),
        Paste => (Box::new(input::Paste), locked),
        SelectAll => (Box::new(input::SelectAll), false),
        Upper => (Box::new(LineUpper), locked),
        Lower => (Box::new(LineLower), locked),
        Random => (Box::new(transform::Edit(transform::Op::RandomCase)), locked),
        Search => (Box::new(SearchInternet), false),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
enum Reorder {
    Up,
    Down,
    Toggle,
}
fn arrange(layout: &mut Vec<Item>, item: Item, how: Reorder) {
    if let Some(i) = layout.iter().position(|v| *v == item) {
        match how {
            Reorder::Up if i > 0 => layout.swap(i, i - 1),
            Reorder::Down if i + 1 < layout.len() => layout.swap(i, i + 1),
            Reorder::Toggle if layout.len() > 1 => {
                layout.remove(i);
            }
            _ => {}
        }
    } else if matches!(how, Reorder::Toggle) {
        layout.push(item)
    }
}

impl Pad {
    pub(in crate::editor) fn change_desktop(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Options),
    ) {
        let mut next = self.settings.extra.clone();
        edit(&mut next);
        self.settings.feedback.clear();
        if next == self.settings.extra && !matches!(self.settings.page, Page::General) {
            cx.notify();
            return;
        }
        if let Some(store) = &self.recovery.store {
            if let Err(e) = store.save_desktop(&next) {
                self.settings.feedback = format!("Could not save preferences · {e}");
                self.status = self.settings.feedback.clone();
                cx.notify();
                return;
            }
        } else {
            self.settings.feedback = "Settings storage unavailable".into();
            cx.notify();
            return;
        }
        self.settings.extra = next.clone();
        for other in self.peers(cx) {
            other.update(cx, |peer, cx| {
                peer.settings.extra = next.clone();
                cx.notify()
            });
        }
        cx.notify();
    }

    pub(super) fn desktop_fields(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        let opts = &self.settings.extra;
        self.settings.feedback.clear();
        let initial = match page {
            Page::Print => opts.print_templates.to_vec(),
            Page::Delimiter => vec![
                opts.pair[0].to_string(),
                opts.pair[1].to_string(),
                opts.word_chars.clone(),
            ],
            Page::Misc => vec![opts.proxy.clone().unwrap_or_default()],
            Page::Performance => vec![self.settings.prefs.limit_field_mib().to_string()],
            Page::Engine => vec![match &opts.engine {
                Engine::Custom(template) => template.clone(),
                _ => String::new(),
            }],
            _ => vec![],
        };
        self.settings.fields = initial
            .into_iter()
            .map(|value| {
                cx.new(|cx| {
                    InputState::new(w, cx)
                        .default_value(value)
                        .validate(|s, _| s.len() <= 2048)
                })
            })
            .collect();
        if let Some(field) = self
            .settings
            .fields
            .get(if page == Page::Delimiter { 2 } else { 0 })
        {
            field.update(cx, |s, cx| s.focus(w, cx));
        }
    }

    fn set_folder(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.recovery.store.clone() else {
            return;
        };
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(i18n::labels(self.settings.prefs.turkish)("Choose").into()),
        });
        let prefs = self.settings.prefs;
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Ok(Some(paths))) = dialog.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let folder = path.clone();
            let result = cx
                .background_spawn(async move {
                    match page {
                        Page::Backup => store.check_backup_folder(&folder).map(|_| None),
                        Page::Cloud => match store.write_portable(&folder, prefs, true) {
                            Ok(()) => Ok(None),
                            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                                store.read_portable(&folder).map(Some)
                            }
                            Err(e) => Err(e),
                        },
                        _ => Ok(None),
                    }
                })
                .await;
            let _ = view.update_in(cx, |pad, w, cx| match result {
                Ok(loaded) => {
                    pad.change_desktop(cx, |options| match page {
                        Page::Backup => options.backups = Some(path),
                        Page::Cloud => options.cloud = Some(path),
                        _ => options.directory = Directory::Fixed(path),
                    });
                    if let Some(loaded) = loaded
                        && pad.settings.feedback.is_empty()
                    {
                        pad.apply_settings(loaded, w, cx);
                        pad.save_settings();
                        for peer in pad.peers(cx) {
                            let handle = peer.read(cx).handle;
                            cx.defer(move |cx| {
                                let _ = handle.update(cx, |_, w, cx| {
                                    peer.update(cx, |p, cx| p.apply_settings(loaded, w, cx))
                                });
                            });
                        }
                    }
                }
                Err(e) => {
                    pad.settings.feedback = format!("Folder unavailable · {e}");
                    cx.notify();
                }
            });
        })
        .detach()
    }

    pub(super) fn submit_fields(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        let value = |i: usize| self.settings.fields[i].read(cx).value().to_string();
        let tr = i18n::labels(self.settings.prefs.turkish);
        self.settings.feedback.clear();
        match page {
            Page::Print => {
                let fields = std::array::from_fn(value);
                self.change_desktop(cx, |o| o.print_templates = fields);
            }
            Page::Delimiter => {
                let (l, r, chars) = (value(0), value(1), value(2));
                let one = |s: &str| {
                    s.chars()
                        .next()
                        .filter(|c| !c.is_whitespace() && c.len_utf8() == s.len())
                };
                if let (Some(a), Some(b)) = (one(&l), one(&r)) {
                    self.change_desktop(cx, |opts| {
                        opts.pair = [a, b];
                        opts.word_chars = chars
                    });
                } else {
                    self.settings.feedback = tr("Enter one character on each side.").into()
                }
            }
            Page::Performance => {
                if let Some(n) = value(0)
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=2046).contains(n))
                {
                    self.change_settings(Change::Limit(n), w, cx);
                } else {
                    self.settings.feedback = tr("Enter 1 to 2046 MiB.").into()
                }
            }
            Page::Misc => {
                let proxy = value(0).trim().to_owned();
                self.change_desktop(cx, |o| o.proxy = (!proxy.is_empty()).then_some(proxy));
            }
            Page::Engine => {
                let engine = Engine::Custom(value(0).trim().to_owned());
                match external::query(&engine, "test") {
                    Ok(_) => self.change_desktop(cx, |o| o.engine = engine),
                    Err(msg) => self.settings.feedback = tr(msg).into(),
                }
            }
            _ => return,
        }
        if self.settings.feedback.is_empty() {
            self.settings.feedback = tr("Applied").into()
        }
        cx.notify()
    }

    pub(super) fn desktop_page(
        &self,
        page: Page,
        colors: chrome::Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let o = &self.settings.extra;
        let prefs = self.settings.prefs;
        let tr = i18n::labels(prefs.turkish);
        let row = || div().flex().flex_wrap().gap_2().items_center();
        let group = |name: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .border_1()
                .border_color(rgb(colors.line))
                .rounded_md()
                .py_2()
                .px_3()
                .min_w_0()
                .flex_shrink_0()
                .child(
                    div()
                        .text_color(rgb(colors.muted))
                        .font_weight(FontWeight::MEDIUM)
                        .child(tr(name)),
                )
        };
        let btn = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .border_1()
                .border_color(rgb(colors.line))
                .rounded_md()
                .py_1()
                .px_2()
                .hover(move |s| s.bg(rgb(colors.soft)))
                .child(tr(label))
        };
        let select = |label: &'static str, active: bool, radio: bool| {
            let mark = match (radio, active) {
                (true, true) => "◉",
                (true, false) => "○",
                (false, true) => "☑",
                (false, false) => "☐",
            };
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .aria_selected(active)
                .cursor_pointer()
                .py_1()
                .child(format!("{mark}  {}", tr(label)))
        };
        let field = |id: usize, label: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .child(tr(label))
                .child(Input::new(&self.settings.fields[id]).aria_label(tr(label)))
        };
        let apply =
            || btn("Apply").on_click(cx.listener(move |p, _, w, cx| p.submit_fields(page, w, cx)));
        let choose =
            || btn("Browse…").on_click(cx.listener(move |p, _, w, cx| p.set_folder(page, w, cx)));
        let current = |path: Option<&PathBuf>, fallback: &'static str| {
            div()
                .min_w_0()
                .truncate()
                .child(path.map_or_else(|| tr(fallback).to_owned(), |p| p.display().to_string()))
        };
        let body = div().flex().flex_col().gap_3().min_w_0();
        let content = match page {
            Page::Directory => {
                body.child(group("Default Open/Save file Directory")
                .child(select("Follow current document",o.directory==Directory::Current,true).on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|{o.directory=Directory::Current;o.last=None}))))
                .child(select("Remember last used directory",o.directory==Directory::Last,true).on_click(cx.listener(|p,_,_,cx|{
                    if p.settings.extra.directory == Directory::Last { return; }
                    let last=p.workspace.recent.first().and_then(|r|r.path.parent()).map(|p|p.to_owned());
                    p.change_desktop(cx,|o|{o.directory=Directory::Last;o.last=last});
                })))
                .when(o.directory==Directory::Last && o.last.is_some(), |s| s.child(current(o.last.as_ref(),"")))
                .child(select("Always use this folder",matches!(o.directory,Directory::Fixed(_)),true).on_click(cx.listener(move|p,_,w,cx|p.set_folder(Page::Directory,w,cx))))
                .when_some(if let Directory::Fixed(path)=&o.directory{Some(path)}else{None},|s,path|s.child(current(Some(path),"")))
                .child(row().child(choose())))
            },
            Page::Instances => {
                body.child(group("Multi-instance settings")
                .child(select("Use the active window",!o.new_window,true).on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|o.new_window=false))))
                .child(select("Open external files in a new window",o.new_window,true).on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|o.new_window=true)))))
                .child(group("Customize insert Date Time")
                .child(select("Time before date (short and long)",prefs.reverse_date,false).on_click(cx.listener(|p,_,w,cx|p.change_settings(Change::ReverseDate(!p.settings.prefs.reverse_date),w,cx))))
                .child(tr("Set the custom format in Edit → Insert → Date Time (customized).")))
            },
            Page::Delimiter => {
                body.child(group("Word character list").child(field(2,"Additional word characters")))
                .child(group("Delimiter selection (⌥ double-click)")
                .child(row().child(field(0,"Open").flex_1()).child(field(1,"Close").flex_1()))
                .child(select("Allow on several lines",o.multiline,false).on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|o.multiline = !o.multiline))))
                .child(row().child(apply())))
            },
            Page::Performance => {
                body.child(group("Large File Restriction")
                .child(select("Apply restrictions at this size",prefs.large_limit_mib>0,false).on_click(cx.listener(|p,_,w,cx|{
                    if p.settings.prefs.large_limit_mib>0{p.change_settings(Change::Limit(0),w,cx)}else{p.submit_fields(Page::Performance,w,cx)}
                })))
                .child(field(0,"Large file size (1–2046 MiB)")).child(row().child(apply()))
                .child(select("Disable syntax highlighting",prefs.limit_syntax,false).on_click(cx.listener(|p,_,w,cx|p.change_settings(Change::LimitSyntax(!p.settings.prefs.limit_syntax),w,cx))))
                .child(select("Disable completion and automatic pairs",prefs.limit_completion,false).on_click(cx.listener(|p,_,w,cx|p.change_settings(Change::LimitCompletion(!p.settings.prefs.limit_completion),w,cx))))
                .child(select("Disable smart highlighting and tag matching",prefs.limit_highlighting,false).on_click(cx.listener(|p,_,w,cx|p.change_settings(Change::LimitHighlighting(!p.settings.prefs.limit_highlighting),w,cx))))
                .child(tr("Paged files always use plain text.")))
            },
            Page::Cloud => {
                body.child(group("Settings on cloud")
                .child(select("No Cloud",o.cloud.is_none(),true).on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|o.cloud=None))))
                .child(current(o.cloud.as_ref(),"Choose a synced folder"))
                .child(row().child(choose()))
                .child(tr("An existing settings file will be loaded. Documents and local paths stay on this Mac.")))
                .child(group("Clickable Link Settings").child(select("⌘ click to open HTTP and HTTPS links",o.links,false).on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|o.links = !o.links)))))
            },
            Page::Engine => {
                body.child(group("Search Engine")
                .children([("DuckDuckGo",Engine::DuckDuckGo),("Google",Engine::Google),("Yahoo!",Engine::Yahoo),("Stack Overflow",Engine::StackOverflow)].into_iter().map(|(label,engine)|select(label,o.engine==engine,true).on_click(cx.listener(move|p,_,_,cx|p.change_desktop(cx,|o|o.engine=engine.clone())))))
                .child(field(0,"Custom HTTPS search URL"))
                .child("https://example.org/search?q=$(CURRENT_WORD)")
                .child(row().child(apply()).when(matches!(o.engine,Engine::Custom(_)),|s|s.child(tr("Custom engine active")))))
            },
            Page::Backup => {
                body.child(current(o.backups.as_ref(),"Private local backup folder"))
                .child(row().child(choose()).child(btn("Use default folder").on_click(cx.listener(|p,_,_,cx|p.change_desktop(cx,|o|o.backups=None)))))
            },
            Page::Misc => {
                body.child(group("Updater proxy")
                .child(field(0,"HTTP proxy (host:port)"))
                .child(row().child(apply()).child(btn("Use system settings").on_click(cx.listener(|p,_,w,cx|{p.change_desktop(cx,|o|o.proxy=None);if p.settings.feedback.is_empty(){p.desktop_fields(Page::Misc,w,cx);}}))))
                .child(if o.proxy.is_none(){tr("Using system settings")}else{tr("Custom proxy active")}))
            },
            Page::Menus => {
                body.children([false,true].map(|tabs|{
                let (title,active,all)=if tabs{("Tab menu",&o.tabs,TABS)}else{("Editor menu",&o.editor,EDITOR)};
                let entries=active.iter().chain(all.iter().filter(|x|!active.contains(x)));
                group(title).children(entries.enumerate().map(|(index,&item)|{
                    let enabled=index<active.len();
                    let handler=move|how|cx.listener(move|p,_,_,cx|p.change_desktop(cx,|o|arrange(if tabs{&mut o.tabs}else{&mut o.editor},item,how)));
                    div().id(("menu-command",item as usize)).flex().items_center().justify_between()
                        .child(select(command_label(item),enabled,false).on_click(handler(Reorder::Toggle)))
                        .child(row().when(enabled && index>0,|s|s.child(btn("↑").on_click(handler(Reorder::Up))))
                        .when(enabled && index+1<active.len(),|s|s.child(btn("↓").on_click(handler(Reorder::Down)))))
                })).child(row().child(btn(if tabs{"Reset tab menu"}else{"Reset editor menu"}).on_click(cx.listener(move|p,_,_,cx|p.change_desktop(cx,|o|if tabs{o.tabs=Options::default().tabs}else{o.editor=Options::default().editor})))))
            }))
            },
            _=>body,
        };
        content.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Copy, EDITOR, Options, Pin, Random, Reorder, TABS, arrange, editor_action};
    #[test]
    fn editor_and_tab_commands_reorder_independently() {
        let mut o = Options::default();
        arrange(&mut o.editor, Random, Reorder::Toggle);
        arrange(&mut o.editor, Random, Reorder::Up);
        assert_eq!(o.editor[5], Random);
        assert_eq!(o.tabs, TABS);
        arrange(&mut o.tabs, Pin, Reorder::Down);
        assert_eq!(o.tabs[1], Pin);
        assert!(editor_action(Pin, false, true).is_none());
        assert!(editor_action(Random, true, true).unwrap().1);
        assert!(!editor_action(Random, false, true).unwrap().1);
        assert!(editor_action(Copy, false, false).unwrap().1);
        assert!(editor_action(Copy, true, true).is_some());
        assert!(
            EDITOR
                .iter()
                .all(|i| editor_action(*i, false, true).is_some())
        );
        assert!(
            TABS.iter()
                .all(|i| editor_action(*i, false, true).is_none())
        );
        assert_ne!(o, Options::default());
    }
}
