use super::*;
use chrome::Colors;
use gpui_kit::assets::{self, IconName as I};
use gpui_kit::component::{Icon, tooltip::Tooltip};
use std::borrow::Cow;

// Keep only the additional glyphs needed by this toolbar in the executable.
assets::icon_assets!(
    ExtraIcons,
    [
        FilePlus,
        Radio,
        Save,
        SavePen,
        SaveAll,
        Printer,
        FileX,
        Scissors,
        ClipboardPaste,
        FolderSearch,
        ZoomIn,
        ZoomOut,
        TextWrap,
        Pilcrow,
        Bookmark,
        FoldVertical,
        UnfoldVertical,
        Circle,
        CircleStop,
        Columns2,
        FileDiff,
        FileCode,
        Braces,
        ListOrdered,
        FolderTree,
        LocateFixed,
        Package,
    ]
);

pub(crate) struct EditorAssets;
impl AssetSource for EditorAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if path == super::welcome::CRAB {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/svg/NotepadRR-crab.svg"
            ))));
        }
        if let Some(data) = ExtraIcons.load(path)? {
            return Ok(Some(data));
        }
        assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        Ok(paths)
    }
}

struct Tool {
    name: &'static str,
    icon: I,
    action: Box<dyn Action>,
    active: bool,
    enabled: bool,
}

impl Tool {
    fn new(name: &'static str, icon: I, action: impl Action) -> Self {
        Self {
            name,
            icon,
            action: Box::new(action),
            active: false,
            enabled: true,
        }
    }
    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
    fn draw(
        self,
        colors: Colors,
        large: bool,
        turkish: bool,
        pad: WeakEntity<Pad>,
    ) -> impl IntoElement + use<> {
        let Self {
            name,
            icon,
            action,
            active,
            enabled,
        } = self;
        let Colors { line, ink, .. } = colors;
        let translated = i18n::labels(turkish)(name);
        div()
            .id(name)
            .role(Role::Button)
            .aria_label(translated)
            .size(px(if large { 33. } else { 27. }))
            .rounded(px(5.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .tooltip(move |w, cx| Tooltip::new(translated).build(w, cx))
            .when(active, |s| s.bg(rgb(line)))
            .when(!enabled, |s| s.opacity(0.33))
            .when(enabled, |s| {
                s.cursor_pointer()
                    .hover(move |s| s.bg(rgb(line)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(move |_, w, cx| {
                        // A cached button must target the current tab even after a switch.
                        let Some(pad) = pad.upgrade() else { return };
                        let pad = pad.read(cx);
                        let Some(tab) = pad.tabs.get(pad.active) else {
                            return;
                        };
                        if !pad.panes.comparing() {
                            tab.editor.focus_handle(cx).focus(w, cx);
                        }
                        w.dispatch_action(action.boxed_clone(), cx);
                    })
            })
            .text_color(rgb(if icon == I::CircleStop { 0xe44542 } else { ink }))
            .child(Icon::new(icon).size(px(if large { 20. } else { 16. })))
    }
}

#[derive(Default, Clone, Copy, Eq, PartialEq)]
struct State {
    paged: bool,
    range_edit: bool,
    monitoring: bool,
    busy: bool,
    comparing: bool,
    split: bool,
    recording: bool,
    playable: bool,
    wrap: bool,
    numbers: bool,
    whitespace: bool,
    settings: bool,
    library: bool,
    find: bool,
}

impl State {
    fn groups(&self) -> [Vec<Tool>; 7] {
        let edit = !self.paged && !self.comparing;
        let save = edit && !self.busy;
        let write_text = (edit || self.range_edit) && !self.comparing;
        let normal = !self.comparing;
        [
            vec![
                Tool::new("New  ⌘N", I::FilePlus, NewTab),
                Tool::new("Open  ⌘O", I::FolderOpen, Open),
                Tool::new("Save  ⌘S", I::Save, Save).enabled(write_text && !self.busy),
                Tool::new("Save as  ⇧⌘S", I::SavePen, SaveAs).enabled(save),
                Tool::new("Save all  ⌥⌘S", I::SaveAll, SaveAll).enabled(normal && !self.busy),
                Tool::new("Monitoring (tail -f)  ⇧⌘Y", I::Radio, ToggleMonitoring)
                    .enabled(normal && !self.busy)
                    .active(self.monitoring),
                Tool::new("Print  ⌘P", I::Printer, PrintDocument).enabled(save),
                Tool::new("Close tab  ⌘W", I::FileX, CloseTab).enabled(!self.busy && normal),
            ],
            vec![
                Tool::new("Cut  ⌘X", I::Scissors, input::Cut).enabled(write_text),
                Tool::new("Copy  ⌘C", I::Copy, input::Copy).enabled(normal),
                Tool::new("Paste  ⌘V", I::ClipboardPaste, input::Paste).enabled(write_text),
            ],
            vec![
                Tool::new("Undo  ⌘Z", I::Undo2, input::Undo).enabled(write_text),
                Tool::new("Redo  ⇧⌘Z", I::Redo2, input::Redo).enabled(write_text),
            ],
            vec![
                Tool::new("Find  ⌘F", I::Search, input::Search).enabled(normal),
                Tool::new("Replace  ⌥⌘F", I::Replace, input::Replace).enabled(edit),
                Tool::new("Advanced find  ⇧⌘F", I::FolderSearch, AdvancedFind)
                    .enabled(normal)
                    .active(self.find),
                Tool::new("Toggle bookmark  ⌘F2", I::Bookmark, ToggleMark).enabled(edit),
            ],
            vec![
                Tool::new("Zoom in  ⌘+", I::ZoomIn, ZoomIn).enabled(normal),
                Tool::new("Zoom out  ⌘−", I::ZoomOut, ZoomOut).enabled(normal),
            ],
            vec![
                Tool::new("Word wrap  ⌥⌘W", I::TextWrap, Wrap)
                    .enabled(normal)
                    .active(self.wrap),
                Tool::new("Line numbers", I::ListOrdered, ToggleNumbers).active(self.numbers),
                Tool::new("Whitespace", I::Pilcrow, ToggleWhitespace).active(self.whitespace),
                Tool::new("Fold all  ⌥⌘[", I::FoldVertical, Fold).enabled(edit),
                Tool::new("Unfold all  ⌥⌘]", I::UnfoldVertical, Unfold).enabled(edit),
                Tool::new("Choose language  ⌥⌘L", I::Braces, ChooseLanguage)
                    .enabled(edit && cfg!(feature = "syntax")),
            ],
            vec![
                Tool::new(
                    if self.recording {
                        "Stop recording  ⌥⌘R"
                    } else {
                        "Record macro  ⌥⌘R"
                    },
                    if self.recording {
                        I::CircleStop
                    } else {
                        I::Circle
                    },
                    RecordMacro,
                )
                .enabled(edit || self.recording),
                Tool::new("Play macro  ⌥⌘P", I::Play, PlayMacro).enabled(edit && self.playable),
                Tool::new("Saved macros  ⇧⌘M", I::SquareTerminal, SavedMacros).active(self.library),
            ],
        ]
    }

    fn fixed(&self) -> [Tool; 3] {
        [
            Tool::new(
                if self.split {
                    "Join editors  ⌥⌘2"
                } else {
                    "Split editor  ⌥⌘2"
                },
                I::Columns2,
                SplitView,
            )
            .active(self.split),
            Tool::new(
                if self.comparing {
                    "Exit comparison  ⌥⌘D"
                } else {
                    "Compare editors  ⌥⌘D"
                },
                I::FileDiff,
                CompareTabs,
            )
            .active(self.comparing)
            .enabled(!self.paged || self.comparing),
            Tool::new("Settings  ⌘,", I::Settings, ShowSettings).active(self.settings),
        ]
    }
}

pub(super) struct CommandBar {
    state: State,
    colors: Colors,
    large: bool,
    turkish: bool,
    pad: WeakEntity<Pad>,
    command_scroll: ScrollHandle,
}

impl Pad {
    pub(super) fn toolbar(
        &mut self,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tab = &self.tabs[self.active];
        let state = State {
            monitoring: tab.monitor.is_some(),
            paged: tab.file.as_ref().and_then(Source::page).is_some(),
            range_edit: !tab.read_only && tab.file.as_ref().is_some_and(Source::editing_window),
            busy: tab.saving || tab.reading,
            comparing: self.panes.comparing(),
            split: self.panes.split(),
            recording: self.tape.recording(),
            playable: self.tape.ready(),
            wrap: tab.wrap,
            numbers: self.settings.prefs.numbers,
            whitespace: self.settings.prefs.whitespace,
            settings: self.settings.visible,
            library: self.library.visible(),
            find: self.find.is_some(),
        };
        let large = self.settings.prefs.large_icons;
        let turkish = self.settings.prefs.turkish;
        // Keystrokes and caret motion update the document, not the command bar.
        // GPUI invalidates the cached subtree on bounds, hover and scroll changes.
        if self.command_bar.as_ref().is_none_or(|bar| {
            let bar = bar.read(cx);
            (bar.state, bar.colors, bar.large, bar.turkish) != (state, colors, large, turkish)
        }) {
            let pad = cx.weak_entity();
            self.command_bar = Some(cx.new(|_| CommandBar {
                state,
                colors,
                large,
                turkish,
                pad,
                command_scroll: self.command_scroll.clone(),
            }));
        }
        let bar = self.command_bar.as_ref().unwrap().clone();
        // Replaying paint commands does not rebuild the accessibility tree.
        if w.is_a11y_active() {
            return bar.into_any_element();
        }
        bar.cached(
            StyleRefinement::default()
                .w_full()
                .h(px(if large { 41. } else { 35. }))
                .flex_shrink_0(),
        )
        .into_any_element()
    }
}

impl Render for CommandBar {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (colors, large, state) = (self.colors, self.large, self.state);
        let mut groups = div()
            .id("commands")
            .min_w_0()
            .flex_1()
            .flex()
            .items_center()
            .overflow_x_scroll()
            .track_scroll(&self.command_scroll);
        for (i, group) in state.groups().into_iter().enumerate() {
            if i != 0 {
                groups = groups.child(
                    div()
                        .flex_shrink_0()
                        .mx(px(6.))
                        .h(px(16.))
                        .w(px(1.))
                        .bg(rgb(colors.line)),
                );
            }
            groups = groups.children(
                group
                    .into_iter()
                    .map(|tool| tool.draw(colors, large, self.turkish, self.pad.clone())),
            );
        }
        // Cached views are laid out as independent roots. Bound the scroll
        // area so the three fixed commands remain visible in narrow windows.
        div()
            .flex()
            .w(w.viewport_size().width)
            .min_w_0()
            .items_center()
            .h(px(if large { 41. } else { 35. }))
            .px_2()
            .flex_shrink_0()
            .bg(rgb(colors.bg))
            .border_b_1()
            .border_color(rgb(colors.line))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(groups)
                    .child(gpui_kit::component::scroll::ScrollableMask::vertical_wheel(
                        &self.command_scroll,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .pl_1()
                    .when(w.viewport_size().width < px(860.), |bar| {
                        bar.border_l_1().border_color(rgb(colors.line))
                    })
                    .children(
                        state
                            .fixed()
                            .into_iter()
                            .map(|tool| tool.draw(colors, large, self.turkish, self.pad.clone())),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{AssetSource, EditorAssets, State};

    #[test]
    fn welcome_crab_renders_in_color_without_an_icon_tile() {
        let bytes = EditorAssets
            .load(super::super::welcome::CRAB)
            .unwrap()
            .unwrap();
        let renderer = gpui_kit::SvgRenderer::new(std::sync::Arc::new(EditorAssets));
        let frame = renderer.render_single_frame(&bytes, 1.0).unwrap();
        let pixels = frame.as_bytes(0).unwrap();
        assert_eq!(pixels.len(), 190 * 168 * 4);
        assert_eq!(pixels[3], 0);
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] == 255 && p[0].abs_diff(p[2]) > 120)
        );
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] == 0)
                .count()
                > 190 * 168 / 4
        );
    }

    #[test]
    fn toolbar_has_unique_labels_and_embedded_icons() {
        for state in [
            State::default(),
            State {
                recording: true,
                split: true,
                comparing: true,
                ..Default::default()
            },
        ] {
            let mut seen = std::collections::HashSet::new();
            for tool in state.groups().into_iter().flatten().chain(state.fixed()) {
                assert!(seen.insert(tool.name));
                assert!(
                    EditorAssets.load(&tool.icon.path()).unwrap().is_some(),
                    "{}",
                    tool.name
                );
            }
        }
    }

    #[test]
    fn paged_toolbar_keeps_copy_and_disables_writes() {
        use super::I;
        let state = State {
            paged: true,
            ..Default::default()
        };
        let tools: Vec<_> = state.groups().into_iter().flatten().collect();
        let enabled = |icon| tools.iter().find(|t| t.icon == icon).unwrap().enabled;
        for icon in [
            I::Save,
            I::SavePen,
            I::Printer,
            I::Scissors,
            I::ClipboardPaste,
            I::Replace,
        ] {
            assert!(!enabled(icon));
        }
        assert!(enabled(I::Copy) && enabled(I::Search) && enabled(I::Radio));
    }

    #[test]
    fn range_toolbar_enables_edits_and_save_without_partial_exports() {
        use super::I;
        let state = State {
            paged: true,
            range_edit: true,
            ..Default::default()
        };
        let tools: Vec<_> = state.groups().into_iter().flatten().collect();
        let enabled = |icon| tools.iter().find(|t| t.icon == icon).unwrap().enabled;
        for icon in [I::Save, I::Scissors, I::ClipboardPaste, I::Undo2, I::Redo2] {
            assert!(enabled(icon));
        }
        assert!(!enabled(I::SavePen) && !enabled(I::Printer));
    }

    #[test]
    fn monitor_is_visible_while_paused_and_unavailable_during_compare() {
        for comparing in [true, false] {
            let state = State {
                paged: true,
                monitoring: true,
                comparing,
                ..State::default()
            };
            let button = state
                .groups()
                .into_iter()
                .flatten()
                .find(|t| t.icon == super::I::Radio)
                .unwrap();
            assert!(button.active);
            assert_eq!(button.enabled, !comparing);
        }
    }
}
