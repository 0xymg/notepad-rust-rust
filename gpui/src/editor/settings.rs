mod desktop;
pub(super) mod styles;
mod theme_xml;
use super::*;
pub(super) use desktop::{command_label, editor_action};
use gpui_kit::component::{
    Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};
use gpui_kit::component::{Theme, ThemeMode};
use input::{Input, InputState};
use rspad::recovery::preferences::desktop::{Directory, Engine, Item, Options};
use rspad::recovery::preferences::{
    Appearance, Indentation, Language, NewEncoding, NewEnding, Preferences, PrintField,
    PrintSettings as PrintPrefs, TabLayout, Typeface,
};

#[cfg(target_os = "linux")]
use linux::{installed, print::FONTS as PRINT_FONTS};

#[cfg(not(target_os = "linux"))]
const PRINT_FONTS: [&str; 4] = ["Menlo", "Monaco", "Courier", "Helvetica"];

// Every Mac has the fonts the settings offer.
#[cfg(not(target_os = "linux"))]
fn installed(_: &str, _: &App) -> bool {
    true
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    General,
    Toolbar,
    TabBar,
    Editing,
    Editing2,
    DarkMode,
    Margins,
    NewDocument,
    Directory,
    Instances,
    Delimiter,
    Performance,
    Cloud,
    Engine,
    Misc,
    Menus,
    Recent,
    FileAssociation,
    Language,
    Indentation,
    Highlighting,
    Searching,
    Backup,
    Print,
    Completion,
    Style,
    Shortcuts,
}
const PAGES: &[(Page, &str)] = &[
    (Page::General, "General"),
    (Page::Toolbar, "Toolbar"),
    (Page::TabBar, "Tab Bar"),
    (Page::Editing, "Editing 1"),
    (Page::Editing2, "Editing 2"),
    (Page::DarkMode, "Dark Mode"),
    (Page::Margins, "Margins/Border/Edge"),
    (Page::NewDocument, "New Document"),
    (Page::Directory, "Default Directory"),
    (Page::Recent, "Recent Files History"),
    (Page::FileAssociation, "File Association"),
    (Page::Language, "Language"),
    (Page::Indentation, "Indentation"),
    (Page::Highlighting, "Highlighting"),
    (Page::Print, "Print"),
    (Page::Searching, "Searching"),
    (Page::Backup, "Backup"),
    (Page::Completion, "Auto-Completion"),
    (Page::Instances, "Multi-Instance & Date"),
    (Page::Delimiter, "Delimiter"),
    (Page::Performance, "Performance"),
    (Page::Cloud, "Cloud & Link"),
    (Page::Engine, "Search Engine"),
    (Page::Misc, "MISC."),
    (Page::Menus, "Context Menus"),
    (Page::Style, "Style Configurator"),
    (Page::Shortcuts, "Shortcut Mapper"),
];

fn sections() -> impl Iterator<Item = &'static (Page, &'static str)> {
    PAGES
        .iter()
        .filter(|(id, _)| !matches!(id, Page::Style | Page::Shortcuts))
}

#[derive(Clone, Copy)]
enum Panel {
    Preferences,
    Styles,
}

fn panel_bounds(
    panel: Panel,
    viewport: Size<Pixels>,
    compact: bool,
    position: Option<Point<Pixels>>,
) -> Bounds<Pixels> {
    let (width, height) = match (panel, compact) {
        (Panel::Preferences, false) => (874., 446.),
        (Panel::Preferences, true) => (874., 540.),
        (Panel::Styles, false) => (780., 460.),
        (Panel::Styles, true) => (780., 628.),
    };
    let dimensions = size(
        px(width).min((viewport.width - px(24.)).max(px(0.))),
        px(height).min((viewport.height - px(24.)).max(px(0.))),
    );
    let right = viewport.width - dimensions.width;
    let bottom = viewport.height - dimensions.height;
    let origin = position.unwrap_or(point(right / 2., bottom / 2.));
    Bounds::new(
        point(
            origin.x.clamp(px(0.), right),
            origin.y.clamp(px(0.), bottom),
        ),
        dimensions,
    )
}

#[derive(Default)]
pub(super) struct Settings {
    pub prefs: Preferences,
    pub extra: Options,
    fields: Vec<Entity<InputState>>,
    pub(super) feedback: String,
    pub visible: bool,
    position: Option<Point<Pixels>>,
    style_position: Option<Point<Pixels>>,
    grab: Option<Point<Pixels>>,
    pub page: Page,
    sections_scroll: ScrollHandle,
    #[cfg(target_os = "macos")]
    finder_enabled: bool,
    indent_language: Language,
    designer: Option<styles::Designer>,
    pub(super) signature_index: Option<(EntityId, usize, i32)>,
    pub(super) pair_fields: Option<completion::PairFields>,
    pending: Vec<Change>,
}

impl Settings {
    fn select_page(&mut self, page: Page) {
        self.page = page;
        // Only reveal on navigation. Scrolling the list must not snap back on redraw.
        if let Some(index) = sections().position(|&(id, _)| id == page) {
            self.sections_scroll.scroll_to_item(index);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Change {
    Turkish(bool),
    CustomUi,
    Theme(Appearance),
    Font(Typeface),
    Zoom(i8),
    ResetSize,
    Indent(u8),
    Override(Language, Option<Indentation>),
    NewLanguage(Language),
    NewEnding(NewEnding),
    VirtualSpace(bool),
    CaretWidth(u8),
    Blink(u16),
    Edge(u16),
    ScrollBeyond(bool),
    AlignWrap(bool),
    Layout(TabLayout),
    Preview(bool),
    Switcher(bool),
    MostRecent(bool),
    Tabs(bool),
    Numbers(bool),
    Whitespace(bool),
    Symbols(u8, bool),
    SmartHighlight(bool),
    SmartOther(bool),
    SmartCase(bool),
    SmartWhole(bool),
    SmartUseFind(bool),
    MatchTags(bool),
    TagAttributes(bool),
    Toolbar(bool),
    BackupOnSave(bool, bool),
    CheckpointInterval(u8),
    FirstLineTitle(bool),
    LimitSyntax(bool),
    LimitCompletion(bool),
    LimitHighlighting(bool),
    Limit(u16),
    Confirm(bool),
    ReverseDate(bool),
    Printing(PrintPrefs),
    Large(bool),
    Status(bool),
    HideSingle(bool),
    CloseButtons(bool),
    Completion(bool),
    AutoPairs(u8),
    CustomPairs([[char; 2]; 3]),
    AutoReload(bool),
    ReloadTail(bool),
    Minimum(u8),
    ListExt(bool),
    ListPath(bool),
    HideTabs(bool),
    LockTabs(bool),
    DoubleClose(bool),
    CompactTabs(bool),
    Stripe(bool),
    Guides(bool),
    SmartIndent(bool),
    FocusedLine(bool),
    Encoding(NewEncoding),
    NewWrap(bool),
    HistoryLimit(u8),
    NameOnly(bool),
    SeedSelection(bool),
    SeedWord(bool),
    SeedFolder(bool),
    KeepFind(bool),
    ResultLimit(usize),
    MonoFind(bool),
    GroupHits(bool),
    PreferDisk(bool),
    PurgeResults(bool),
    WrapResults(bool),
    Sources(bool, bool),

    Reset,
}

impl Change {
    fn apply(self, prefs: &mut Preferences) {
        match self {
            Self::Turkish(v) => {
                prefs.turkish = v;
                prefs.custom_ui = false
            }
            Self::CustomUi => {
                prefs.turkish = false;
                prefs.custom_ui = true
            }
            Self::Theme(v) => prefs.appearance = v,
            Self::Font(v) => prefs.font = v,
            Self::Zoom(step) => prefs.zoom(step),
            Self::ResetSize => prefs.size = Preferences::default().size,
            Self::Indent(v) => prefs.indent = v,
            Self::Override(id, v) => prefs.language_indents.set(id, v),
            Self::NewLanguage(id) => prefs.new_language = id,
            Self::NewEnding(e) => prefs.new_ending = e,
            Self::VirtualSpace(v) => prefs.virtual_space = v,
            Self::CaretWidth(v) => prefs.caret_width = v,
            Self::Blink(v) => prefs.blink_ms = v,
            Self::Edge(v) => prefs.edge_column = v,
            Self::ScrollBeyond(v) => prefs.scroll_beyond = v,
            Self::AlignWrap(v) => prefs.align_wrap = v,
            Self::Layout(v) => prefs.tab_layout = v,
            Self::Preview(v) => prefs.tab_preview = v,
            Self::Switcher(v) => prefs.switcher = v,
            Self::MostRecent(v) => prefs.switcher_mru = v,
            Self::Tabs(v) => prefs.hard_tabs = v,
            Self::Numbers(v) => prefs.numbers = v,
            Self::Whitespace(v) => prefs.whitespace = v,
            Self::Symbols(mask, spaces) => {
                prefs.symbols = mask;
                prefs.whitespace = spaces;
            }
            Self::SmartHighlight(v) => prefs.smart_highlight = v,
            Self::SmartOther(v) => prefs.smart_other = v,
            Self::SmartCase(v) => prefs.smart_case = v,
            Self::SmartWhole(v) => prefs.smart_whole = v,
            Self::SmartUseFind(v) => prefs.smart_use_find = v,
            Self::MatchTags(v) => prefs.match_tags = v,
            Self::TagAttributes(v) => prefs.tag_attributes = v,
            Self::Toolbar(v) => prefs.toolbar = v,
            Self::Limit(mib) => {
                prefs.disabled_limit_mib = (mib == 0).then(|| prefs.limit_field_mib());
                prefs.large_limit_mib = mib;
            }
            Self::CheckpointInterval(n) => prefs.recovery_seconds = n,
            Self::FirstLineTitle(v) => prefs.first_line_title = v,
            Self::LimitSyntax(v) => prefs.limit_syntax = v,
            Self::LimitCompletion(v) => prefs.limit_completion = v,
            Self::LimitHighlighting(v) => prefs.limit_highlighting = v,
            Self::Confirm(confirm) => prefs.confirm_save_all = confirm,
            Self::ReverseDate(reverse) => prefs.reverse_date = reverse,
            Self::BackupOnSave(enabled, simple) => {
                prefs.backup_on_save = enabled;
                prefs.simple_backup = simple;
            }
            Self::Printing(options) => prefs.printing = options,
            Self::Large(v) => prefs.large_icons = v,
            Self::Status(v) => prefs.status_bar = v,
            Self::HideSingle(v) => prefs.hide_single = v,
            Self::CloseButtons(v) => prefs.close_buttons = v,
            Self::Completion(v) => prefs.auto_complete = v,
            Self::AutoPairs(v) => prefs.auto_pairs = v,
            Self::CustomPairs(v) => prefs.custom_pairs = v,
            Self::AutoReload(v) => prefs.auto_reload = v,
            Self::ReloadTail(v) => prefs.reload_tail = v,
            Self::Minimum(v) => prefs.completion_min = v,
            Self::ListExt(v) => prefs.list_ext = v,
            Self::ListPath(v) => prefs.list_path = v,
            Self::HideTabs(v) => prefs.hide_tabs = v,
            Self::LockTabs(v) => prefs.lock_tabs = v,
            Self::DoubleClose(v) => prefs.double_close = v,
            Self::CompactTabs(v) => prefs.compact_tabs = v,
            Self::Stripe(v) => prefs.active_stripe = v,
            Self::Guides(v) => prefs.indent_guides = v,
            Self::SmartIndent(v) => prefs.smart_indent = v,
            Self::FocusedLine(v) => prefs.focused_line = v,
            Self::Encoding(v) => prefs.new_encoding = v,
            Self::NewWrap(v) => prefs.new_wrap = v,
            Self::HistoryLimit(v) => prefs.recent_limit = v,
            Self::NameOnly(v) => prefs.recent_name_only = v,
            Self::SeedSelection(v) => prefs.find_selection = v,
            Self::SeedWord(v) => prefs.find_word = v,
            Self::SeedFolder(v) => prefs.find_directory = v,
            Self::KeepFind(v) => prefs.find_stay_open = v,
            Self::ResultLimit(v) => prefs.result_limit = v,
            Self::MonoFind(v) => prefs.find_mono = v,
            Self::GroupHits(v) => prefs.one_result_per_line = v,
            Self::PreferDisk(v) => prefs.prefer_disk = v,
            Self::PurgeResults(v) => prefs.purge_results = v,
            Self::WrapResults(v) => prefs.wrap_results = v,
            Self::Sources(keywords, words) => {
                prefs.completion_keywords = keywords;
                prefs.completion_words = words;
            }
            Self::Reset => *prefs = Preferences::default(),
        }
    }
}

pub(super) fn tab_size(prefs: &Preferences, lang: &str) -> TabSize {
    let indent = prefs.indentation(lang);
    TabSize {
        tab_size: indent.width.into(),
        hard_tabs: indent.tabs,
    }
}

impl Settings {
    pub(super) fn wrap_indent(&self) -> input::WrappingIndent {
        if self.prefs.align_wrap {
            input::WrappingIndent::Same
        } else {
            input::WrappingIndent::None
        }
    }

    pub fn sync_theme(&self, w: &mut Window, cx: &mut App) {
        let system = matches!(
            w.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = self.prefs.appearance.dark(system);
        if dark != Theme::global(cx).is_dark() {
            Theme::change(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(w),
                cx,
            );
        }
    }

    // Replay early input against the saved values if opening the session took a while.
    fn loaded(&mut self, mut prefs: Preferences) -> Preferences {
        for change in self.pending.drain(..) {
            change.apply(&mut prefs);
        }
        prefs
    }
}

impl Pad {
    pub(super) fn restore_settings(
        &mut self,
        result: std::io::Result<Preferences>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.restore_styles();
        let prefs = result.unwrap_or_else(|_| {
            self.status = "Could not read settings · using defaults".into();
            Preferences::default()
        });
        let save = !self.settings.pending.is_empty();
        let prefs = self.settings.loaded(prefs);
        self.apply_settings(prefs, w, cx);
        if save {
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        if let Some(store) = &self.recovery.store {
            if let Err(e) = store.save_preferences(self.settings.prefs) {
                self.settings.feedback = format!("Could not save settings · {e}");
                self.status = self.settings.feedback.clone();
            } else if let Some(path) = &self.settings.extra.cloud
                && let Err(e) = store.write_portable(path, self.settings.prefs, false)
            {
                self.settings.feedback = format!("Cloud settings unavailable · {e}");
                self.status = self.settings.feedback.clone();
            }
        } else {
            self.settings.feedback = "Settings apply to this window only".into();
            self.status = self.settings.feedback.clone();
        }
    }

    fn apply_settings(&mut self, prefs: Preferences, w: &mut Window, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.settings.prefs, prefs);
        i18n::activate(prefs.custom_ui && !prefs.turkish);
        // English and an imported translation share the same Turkish flag.
        if old.custom_ui != prefs.custom_ui {
            self.command_bar = None;
        }
        if (old.turkish != prefs.turkish || old.custom_ui != prefs.custom_ui || prefs.custom_ui)
            && let Some(panel) = &self.find
        {
            panel.translate_inputs(prefs.turkish, w, cx)
        }
        if old.turkish != prefs.turkish
            || old.custom_ui != prefs.custom_ui
            || old.whitespace != prefs.whitespace
            || old.symbols != prefs.symbols
            || old.indent_guides != prefs.indent_guides
        {
            self.frame.dirty = true;
        }
        if old.blink_ms != prefs.blink_ms {
            Theme::update(cx, |theme| {
                theme.cursor_blink = input::CursorBlink::blinking(std::time::Duration::from_millis(
                    prefs.blink_ms.into(),
                ))
            });
        }
        if old.tab_layout != prefs.tab_layout {
            self.reveal_current_tab();
        }
        if old.size != prefs.size {
            self.views.sizes = [None; 2];
        }
        if old.appearance != prefs.appearance {
            self.settings.sync_theme(w, cx);
        }
        if old.recent_limit != prefs.recent_limit {
            self.workspace.recent.truncate(prefs.recent_limit as usize);
            if prefs.recent_limit < old.recent_limit && !self.loading() {
                self.write_later(true, cx);
            }
        }
        if old.recovery_seconds != prefs.recovery_seconds {
            self.schedule(cx);
        }
        if old.large_limit_mib != prefs.large_limit_mib
            || old.limit_syntax != prefs.limit_syntax
            || old.limit_completion != prefs.limit_completion
        {
            for tab in &self.tabs {
                tab.refresh_language(&self.definitions, prefs, true, cx);
            }
        }
        if old.auto_complete != prefs.auto_complete
            || old.auto_pairs != prefs.auto_pairs
            || old.custom_pairs != prefs.custom_pairs
            || old.completion_min != prefs.completion_min
            || old.completion_keywords != prefs.completion_keywords
            || old.completion_words != prefs.completion_words
        {
            for tab in &self.tabs {
                let paged = tab.file.as_ref().and_then(Source::page).is_some();
                tab.editor.update(cx, |state, cx| {
                    state.dismiss_lsp_overlays(cx);
                    completion::configure(
                        state,
                        &state.language_name(),
                        &self.definitions,
                        prefs,
                        paged,
                        tab.file.as_ref().map(Source::path),
                    );
                });
            }
        }
        let indent_changed = old.indent != prefs.indent
            || old.hard_tabs != prefs.hard_tabs
            || old.language_indents != prefs.language_indents;
        let display_changed = old.caret_width != prefs.caret_width
            || old.edge_column != prefs.edge_column
            || old.virtual_space != prefs.virtual_space;
        if old.scroll_beyond != prefs.scroll_beyond {
            for tab in self.tabs.iter().filter(|t| t.monitor.is_none()) {
                for editor in std::iter::once(&tab.editor)
                    .chain(self.panes.mirror_for(tab.editor.entity_id()))
                {
                    editor.update(cx, |s, cx| {
                        s.set_scroll_beyond_last_line((!prefs.scroll_beyond).then_some(0), w, cx)
                    });
                }
            }
        }
        if old.indent_guides != prefs.indent_guides
            || old.smart_indent != prefs.smart_indent
            || old.focused_line != prefs.focused_line
            || indent_changed
            || display_changed
            || old.align_wrap != prefs.align_wrap
            || old.numbers != prefs.numbers
            || old.whitespace != prefs.whitespace
            || old.symbols != prefs.symbols
        {
            for editor in self
                .tabs
                .iter()
                .map(|t| &t.editor)
                .chain(self.panes.mirrors())
            {
                editor.update(cx, |state, cx| {
                    if old.indent_guides != prefs.indent_guides {
                        state.set_indent_guides(prefs.indent_guides, w, cx);
                    }
                    if old.smart_indent != prefs.smart_indent {
                        state.set_smart_indent(prefs.smart_indent, w, cx);
                    }
                    if old.focused_line != prefs.focused_line {
                        state.set_active_line_only_when_focused(prefs.focused_line, w, cx);
                    }
                    if indent_changed {
                        state.set_tab_size(tab_size(&prefs, &state.language_name()), cx);
                    }
                    if display_changed {
                        state.nrr_set_display(
                            prefs.caret_width,
                            prefs.edge_column,
                            prefs.virtual_space,
                            cx,
                        );
                    }
                    if old.align_wrap != prefs.align_wrap {
                        state.set_wrapping_indent(self.settings.wrap_indent(), w, cx);
                    }
                    if old.numbers != prefs.numbers {
                        state.set_line_number(prefs.numbers, w, cx);
                    }
                    if old.symbols != prefs.symbols {
                        state.nrr_set_symbol_mask(prefs.symbols, cx);
                    }
                    if old.whitespace != prefs.whitespace {
                        state.set_show_whitespaces(prefs.whitespace, w, cx);
                    }
                });
            }
        }
        cx.notify();
    }

    pub(super) fn change_settings(
        &mut self,
        change: Change,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reset = matches!(change, Change::Reset);
        self.settings.feedback.clear();
        if reset {
            self.change_desktop(cx, |opts| *opts = Options::default());
            // Never mirror a reset into a cloud folder we failed to disconnect.
            if !self.settings.feedback.is_empty() {
                return;
            }
        }
        let mut next = self.settings.prefs;
        change.apply(&mut next);
        if self.loading() {
            self.settings.pending.push(change);
        }
        if next != self.settings.prefs || reset || matches!(change, Change::Limit(_)) {
            self.apply_settings(next, w, cx);
            if !self.loading() {
                self.save_settings();
                if reset && self.settings.feedback.is_empty() {
                    self.settings.feedback = "Preferences reset".into();
                }
                for peer in self.peers(cx) {
                    let handle = peer.read(cx).handle;
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, w, cx| {
                            peer.update(cx, |p, cx| p.apply_settings(next, w, cx))
                        });
                    });
                }
            }
        }
    }

    pub(super) fn begin_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.comparing() {
            self.exit_review(w, cx);
        }
        self.library.close();
        self.close_search(cx);
        self.dismiss_tools();
        self.dialog_focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn tool_card(
        &self,
        title: &'static str,
        width: f32,
        body: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let chrome::Colors { bg, soft, line, .. } = chrome::Colors::current(cx);
        let card = div()
            .w(px(width))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .min_h_0()
            .rounded_lg()
            .shadow_lg()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(line))
            .bg(rgb(bg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .h(px(32.))
                    .flex_shrink_0()
                    .bg(rgb(soft))
                    .border_b_1()
                    .border_color(rgb(line))
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(i18n::labels(self.settings.prefs.turkish)(title)),
                    )
                    .child(
                        div()
                            .id("close-tool")
                            .role(Role::Button)
                            .aria_label(i18n::labels(self.settings.prefs.turkish)("Close dialog"))
                            .cursor_pointer()
                            .px_1()
                            .rounded_sm()
                            .hover(move |s| s.bg(rgb(line)))
                            .text_size(px(17.))
                            .child("×")
                            .on_click(cx.listener(|p, _, w, cx| {
                                if p.library.visible() {
                                    p.toggle_library(w, cx)
                                } else {
                                    p.close_tools(w, cx)
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .id("tool-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            );
        self.dialog(card, cx)
    }

    pub(super) fn dialog(&self, card: impl IntoElement, cx: &Context<Self>) -> AnyElement {
        self.dialog_overlay(cx).child(card).into_any_element()
    }

    fn dialog_overlay(&self, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("editor-dialog")
            .absolute()
            .inset_0()
            .size_full()
            .occlude()
            .track_focus(&self.dialog_focus)
            .role(Role::Dialog)
            .bg(rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .p_3()
            .on_key_down(cx.listener(|p, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key == "escape" {
                    if p.library.visible() {
                        p.toggle_library(w, cx);
                    } else {
                        p.close_tools(w, cx);
                    }
                    cx.stop_propagation();
                } else {
                    p.manager_key(event, w, cx);
                }
            }))
    }

    pub(super) fn open_settings(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.begin_dialog(w, cx);
        self.settings.grab = None;
        self.settings.visible = true;
        self.settings.select_page(page);
        self.desktop_fields(page, w, cx);
        if page == Page::Indentation {
            self.settings.indent_language = self
                .tabs
                .get(self.active)
                .map(|t| Language::from_id(&t.editor.read(cx).language_name()))
                .unwrap_or_default();
        }
        if page == Page::Completion {
            self.open_pairs(w, cx);
        }
        if page == Page::Shortcuts {
            self.prepare_shortcut_filter(w, cx);
        }
        if page == Page::Style {
            self.open_styles(w, cx);
        }
        self.refresh_finder_status(cx);
    }

    pub(super) fn refresh_finder_status(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if self.settings.visible && self.settings.page == Page::FileAssociation {
            self.settings.finder_enabled = finder::extension_enabled();
            cx.notify();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = cx;
    }

    pub(super) fn toggle_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.settings.visible {
            self.close_tools(w, cx);
        } else {
            let page = match self.settings.page {
                Page::Shortcuts | Page::Style => Page::General,
                other => other,
            };
            self.open_settings(page, w, cx);
        }
    }

    fn language_preference(&self, indent: bool, cx: &Context<Self>) -> AnyElement {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let selected = if indent {
            self.settings.indent_language
        } else {
            self.settings.prefs.new_language
        };
        let label = move |mode: &languages::Mode| match mode.id {
            languages::AUTO if indent => tr("Default settings"),
            languages::AUTO => tr("Automatic"),
            languages::PLAIN => tr("Plain Text"),
            _ => mode.label,
        };
        let pad = cx.weak_entity();
        let name = languages::mode(selected.id())
            .map(label)
            .unwrap_or_default();
        Button::new(if indent {
            "indent-language"
        } else {
            "new-language"
        })
        .small()
        .label(format!("{name}  ▾"))
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
            languages::MODES.iter().fold(
                menu.min_w(px(210.)).max_h(px(270.)).scrollable(true),
                |m, mode| {
                    let id = Language::from_id(mode.id);
                    let pad = pad.clone();
                    m.item(
                        PopupMenuItem::new(label(mode))
                            .checked(selected == id)
                            .on_click(move |_, w, cx| {
                                let _ = pad.update(cx, |p, cx| {
                                    if indent {
                                        p.settings.indent_language = id;
                                        cx.notify();
                                    } else {
                                        p.change_settings(Change::NewLanguage(id), w, cx);
                                    }
                                });
                            }),
                    )
                },
            )
        })
        .into_any_element()
    }

    fn print_field(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        use PrintField::*;
        let tr = i18n::labels(self.settings.prefs.turkish);
        let selected = self.settings.prefs.printing.fields[index];
        let choices = [
            (Blank, "None"),
            (Filename, "File name"),
            (Path, "Full path"),
            (Date, "Date"),
            (Time, "Time"),
            (Page, "Page number"),
            (PageOf, "Page / total"),
            (Count, "Total pages"),
            (Custom, "Custom text"),
        ];
        let pad = cx.weak_entity();
        let position = tr(["Left", "Center", "Right"][index % 3]);
        let name = tr(choices[selected as usize].1);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w(px(125.))
            .child(position)
            .child(
                Button::new(("print-field", index))
                    .small()
                    .label(format!("{name}  ▾"))
                    .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                        choices.into_iter().fold(
                            menu.min_w(px(155.)).max_h(px(240.)).scrollable(true),
                            |m, (field, label)| {
                                let pad = pad.clone();
                                m.item(
                                    PopupMenuItem::new(tr(label))
                                        .checked(field == selected)
                                        .on_click(move |_, w, cx| {
                                            let _ = pad.update(cx, |p, cx| {
                                                let mut settings = p.settings.prefs.printing;
                                                settings.fields[index] = field;
                                                p.change_settings(
                                                    Change::Printing(settings),
                                                    w,
                                                    cx,
                                                );
                                            });
                                        }),
                                )
                            },
                        )
                    }),
            )
            .when(selected == Custom, |s| {
                s.when_some(self.settings.fields.get(index), |s, f| {
                    s.child(Input::new(f).aria_label(position))
                })
            })
            .into_any_element()
    }

    fn choose_page(&mut self, id: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.settings.select_page(id);
        self.desktop_fields(id, w, cx);
        if id == Page::Completion {
            self.open_pairs(w, cx);
        }
        self.refresh_finder_status(cx);
        self.shortcuts.cancel();
        cx.notify();
    }

    pub(super) fn settings_panel(
        &self,
        colors: chrome::Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.settings.visible {
            return None;
        }
        let chrome::Colors {
            bg,
            ink,
            line,
            soft,
            muted,
        } = colors;
        let prefs = self.settings.prefs;
        let tr = i18n::labels(prefs.turkish);
        let page = self.settings.page;
        let button = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .rounded_md()
                .px_3()
                .py_1()
                .border_1()
                .border_color(rgb(line))
                .bg(rgb(bg))
                .hover(move |s| s.bg(rgb(line)))
                .child(tr(label))
        };
        let compact_style = page == Page::Style && chrome::viewport(w).width < px(680.);
        let option = |label: &'static str, active: bool, action: Change| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .rounded_md()
                .min_h(px(27.))
                .max_w_full()
                .whitespace_normal()
                .px(px(if compact_style { 7. } else { 12. }))
                .flex()
                .items_center()
                .border_1()
                .border_color(rgb(if active { ink } else { line }))
                .text_color(rgb(if active { bg } else { ink }))
                .when(active, |s| s.bg(rgb(ink)))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(soft))))
                .child(tr(label))
                .on_click(cx.listener(move |p, _, w, cx| p.change_settings(action, w, cx)))
        };
        let row = || div().flex().flex_wrap().gap_1().items_center();
        let group = |title: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_shrink_0()
                .min_w_0()
                .border_1()
                .border_color(rgb(line))
                .rounded_md()
                .px_3()
                .py_2()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(muted))
                        .mb_1()
                        .child(tr(title)),
                )
        };
        let check = |label: &'static str, active: bool, change: Change| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .aria_selected(active)
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .py_1()
                .child(
                    div()
                        .size(px(15.))
                        .flex_shrink_0()
                        .rounded_sm()
                        .flex()
                        .justify_center()
                        .items_center()
                        .border_1()
                        .border_color(rgb(if active { ink } else { muted }))
                        .when(active, |s| s.bg(rgb(ink)).text_color(rgb(bg)).child("✓")),
                )
                .child(div().min_w_0().whitespace_normal().child(tr(label)))
                .on_click(cx.listener(move |p, _, w, cx| p.change_settings(change, w, cx)))
        };
        let style_group = |label| {
            if compact_style {
                div().flex().w_full().items_center().gap_1().child(
                    div()
                        .w(px(85.))
                        .flex_shrink_0()
                        .text_color(rgb(muted))
                        .child(tr(label)),
                )
            } else {
                group(label)
            }
        };
        let fonts = || {
            style_group("Font").child(
                row().children(
                    [Typeface::Menlo, Typeface::Monaco, Typeface::Courier]
                        .into_iter()
                        .filter(|font| prefs.font == *font || installed(font.name(), cx))
                        .map(|font| option(font.name(), prefs.font == font, Change::Font(font))),
                ),
            )
        };
        let size = || {
            style_group("Size").child(
                row()
                    .child(option("−", false, Change::Zoom(-1)))
                    .child(div().px_2().child(format!("{} px", prefs.size)))
                    .child(option("+", false, Change::Zoom(1)))
                    .child(option("Reset size", false, Change::ResetSize)),
            )
        };
        let themes = || {
            style_group("Appearance").child(
                row().children(
                    [
                        ("System", Appearance::System),
                        ("Light", Appearance::Light),
                        ("Dark", Appearance::Dark),
                    ]
                    .map(|(label, t)| option(label, prefs.appearance == t, Change::Theme(t))),
                ),
            )
        };
        let radio = |label: &'static str, active: bool, change: Change| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .aria_selected(active)
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .min_h(px(23.))
                .child(
                    div()
                        .size(px(14.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(if active { ink } else { muted }))
                        .when(active, |s| {
                            s.child(div().rounded_full().size(px(8.)).bg(rgb(ink)))
                        }),
                )
                .child(div().min_w_0().whitespace_normal().child(tr(label)))
                .on_click(cx.listener(move |p, _, w, cx| p.change_settings(change, w, cx)))
        };
        let pair = || row().items_start().gap_3();
        let column = |name| group(name).flex_1().min_w(px(216.));
        let centered = || {
            div()
                .w_full()
                .max_w(px(414.))
                .mx_auto()
                .flex()
                .flex_col()
                .gap_3()
        };
        let panel = div().flex().flex_col().gap_3();
        let panel = match page {
            Page::General => centered()
                .child(group("Interface language").child(row()
                    .child(option("English",!prefs.turkish && !prefs.custom_ui,Change::Turkish(false)))
                    .child(option("Türkçe",prefs.turkish,Change::Turkish(true)))
                    .when(i18n::available(),|s|s.child(option("Custom",prefs.custom_ui,Change::CustomUi)))
                    .child(button("Import language TSV…").on_click(cx.listener(|p,_,w,cx|p.import_ui_pack(w,cx))))))
                .child(group("Status Bar").child(check("Show status bar",prefs.status_bar,Change::Status(!prefs.status_bar))))
                .child(group("Document List")
                    .child(check("Show extension column",prefs.list_ext,Change::ListExt(!prefs.list_ext)))
                    .child(check("Show path column",prefs.list_path,Change::ListPath(!prefs.list_path))))
                .child(row().child(button("Reset preferences").on_click(cx.listener(|p,_,w,cx|p.change_settings(Change::Reset,w,cx))))),
            Page::Toolbar => centered().child(check("Hide",!prefs.toolbar,Change::Toolbar(!prefs.toolbar)))
                .child(group("Icon size")
                    .child(radio("Small icons",!prefs.large_icons,Change::Large(false)))
                    .child(radio("Large icons",prefs.large_icons,Change::Large(true)))),
            Page::TabBar => panel.child(check("Hide",prefs.hide_tabs,Change::HideTabs(!prefs.hide_tabs)))
                .child(group("Tab layout").child(row().children([
                    ("Single line",TabLayout::Single),("Multi-line",TabLayout::MultiLine),("Vertical",TabLayout::Vertical)
                ].map(|(name,layout)|option(name,prefs.tab_layout==layout,Change::Layout(layout))))))
                .child(group("Document Switcher")
                    .child(check("Show switcher on Control-Tab",prefs.switcher,Change::Switcher(!prefs.switcher)))
                    .when(prefs.switcher, |s| s.child(check("Most recently used first",prefs.switcher_mru,Change::MostRecent(!prefs.switcher_mru))))
                    .child(check("Preview documents on hover",prefs.tab_preview,Change::Preview(!prefs.tab_preview))))
                .child(pair().child(column("Behavior")
                    .child(check("Hide when only one tab is open",prefs.hide_single,Change::HideSingle(!prefs.hide_single)))
                    .child(check("Lock (no drag and drop)",prefs.lock_tabs,Change::LockTabs(!prefs.lock_tabs)))
                    .child(check("Double click to close document",prefs.double_close,Change::DoubleClose(!prefs.double_close))))
                .child(column("Look & feel")
                    .child(check("Reduce",prefs.compact_tabs,Change::CompactTabs(!prefs.compact_tabs)))
                    .child(check("Draw a colored bar on active tab",prefs.active_stripe,Change::Stripe(!prefs.active_stripe)))
                    .child(check("Show close button",prefs.close_buttons,Change::CloseButtons(!prefs.close_buttons))))),
            Page::Editing => panel.child(pair().child(column("Current Line Indicator")
                    .child(check("Only when the editor has focus",prefs.focused_line,Change::FocusedLine(!prefs.focused_line))))
                .when_some(self.tabs.get(self.active), |s,tab| s.child(column("Line Wrap").child(button(if tab.wrap {"Disable wrap for current tab"} else {"Enable wrap for current tab"})
                    .on_click(cx.listener(|p,_,w,cx|p.toggle_wrap(w,cx)))))))
                .child(group("Caret Settings")
                    .child(row().child(tr("Width")).children([("1 px",1),("2 px",2),("3 px",3),("4 px",4)].map(|(label,n)|option(label,prefs.caret_width==n,Change::CaretWidth(n)))))
                    .child(row().child(tr("Blink interval")).children([("Steady",0),("250 ms",250),("500 ms",500),("750 ms",750),("1 s",1000)].map(|(label,n)|option(label,prefs.blink_ms==n,Change::Blink(n))))))
                .child(check("Enable virtual space",prefs.virtual_space,Change::VirtualSpace(!prefs.virtual_space)))
                .child(check("Align wrapped lines with indentation",prefs.align_wrap,Change::AlignWrap(!prefs.align_wrap)))
                .child(check("Enable scrolling beyond last line",prefs.scroll_beyond,Change::ScrollBeyond(!prefs.scroll_beyond)))
                .child(fonts()).child(size()),
            Page::Editing2=>panel.child(group("Non-Printing Characters")
                .child(check("Show spaces and tabs",prefs.whitespace,Change::Whitespace(!prefs.whitespace)))
                .children([
                    (symbols::Toggle::Eol, "Show End of Line"),
                    (symbols::Toggle::NonPrinting, "Show Non-Printing Characters"),
                    (symbols::Toggle::Controls, "Show Control Characters & Unicode EOL"),
                    (symbols::Toggle::Wrap, "Show Wrap Symbol"),
                    (symbols::Toggle::All, "Show All Characters"),
                ].map(|(item,label)| check(label, item.checked(prefs), item.change(prefs))))),
            Page::DarkMode => centered().child(themes()),
            Page::Margins => panel.child(pair()
                .child(column("Indent Guide").child(check("Show indent guides",prefs.indent_guides,Change::Guides(!prefs.indent_guides))))
                .child(column("Line Number").child(check("Display line numbers",prefs.numbers,Change::Numbers(!prefs.numbers)))))
                .child(group("Vertical Edge Settings")
                    .child(row().children([("No edge",0),("72",72),("80",80),("100",100),("120",120)].map(|(label,n)|option(label,prefs.edge_column==n,Change::Edge(n)))))
                    .when(prefs.edge_column>0,|s|s.child(row().child(tr("Column"))
                        .child(option("−",false,Change::Edge(prefs.edge_column.saturating_sub(1))))
                        .child(div().w(px(32.)).text_center().child(prefs.edge_column.to_string()))
                        .child(option("+",false,Change::Edge((prefs.edge_column+1).min(512))))))),
            Page::NewDocument => panel
                .child(group("Format (Line ending)").child(row().children([("Unix (LF)",NewEnding::Lf),("Windows (CR LF)",NewEnding::Crlf),("Macintosh (CR)",NewEnding::Cr)].map(|(name,value)|option(name,prefs.new_ending==value,Change::NewEnding(value))))))
                .when(cfg!(feature="syntax"), |p|p.child(group("Default language").child(row().child(self.language_preference(false,cx)))))
                .child(check("Use the first line as the tab title for untitled documents",prefs.first_line_title,Change::FirstLineTitle(!prefs.first_line_title)))
                .child(group("Line Wrap").child(check("Wrap new documents",prefs.new_wrap,Change::NewWrap(!prefs.new_wrap))))
                .child(group("Encoding").child(
                    div().id("new-document-encoding").max_h(px(240.)).overflow_y_scroll()
                        .children(NewEncoding::ALL.chunks(2).map(|pair|row().children(pair.iter().map(|&enc|
                            radio(enc.label(),prefs.new_encoding==enc,Change::Encoding(enc)).flex_1())))))),
            Page::Indentation => {
                let id=self.settings.indent_language;
                let specific=id!=Language::default();
                let indent=prefs.indentation(id.id());
                let inherited=prefs.language_indents.get(id).is_none();
                let tabs=|tabs| if specific {Change::Override(id,Some(Indentation{tabs,..indent}))} else {Change::Tabs(tabs)};
                let width=|width| if specific {Change::Override(id,Some(Indentation{width,..indent}))} else {Change::Indent(width)};
                panel.child(group("Indent Settings")
                    .child(row().child(self.language_preference(true,cx)))
                    .when(specific,|s| s.child(check("Use default value",inherited,Change::Override(id,inherited.then_some(indent)))))
                    .child(row().child(radio("Spaces",!indent.tabs,tabs(false))).child(radio("Tabs",indent.tabs,tabs(true))))
                    .child(row().child(tr("Tab size"))
                        .child(option("−",false,width(indent.width.saturating_sub(1).max(1))))
                        .child(div().w(px(25.)).text_center().child(indent.width.to_string()))
                        .child(option("+",false,width((indent.width+1).min(16))))
                        .children([("2",2),("4",4),("8",8)].map(|(name,n)|option(name,indent.width==n,width(n))))))
                .child(group("Auto-indent")
                    .child(radio("None",!prefs.smart_indent,Change::SmartIndent(false)))
                    .child(radio("Smart",prefs.smart_indent,Change::SmartIndent(true))))
            }
            Page::Recent => centered().child(group("Recent Files History")
                .child(row().child(tr("Max. number of entries"))
                    .child(option("−",false,Change::HistoryLimit(prefs.recent_limit.saturating_sub(1))))
                    .child(div().w(px(25.)).text_center().child(prefs.recent_limit.to_string()))
                    .child(option("+",false,Change::HistoryLimit((prefs.recent_limit+1).min(30))))
                    .child("(0 – 30)"))
                .child(group("Display")
                    .child(radio("Only File Name",prefs.recent_name_only,Change::NameOnly(true)))
                    .child(radio("Full File Name Path",!prefs.recent_name_only,Change::NameOnly(false)))))
                .child(row().child(button("Recent files…").on_click(cx.listener(|p,_,w,cx| p.recent_panel(w,cx))))
                    .child(button("Clear history").on_click(cx.listener(|p,_,_,cx| {
                        p.workspace.recent.clear(); p.workspace.closed.clear(); p.write_later(true,cx); cx.notify();
                    })))),
            #[cfg(not(target_os = "macos"))]
            Page::FileAssociation => centered()
                .child(group("Default editor")
                    .child(tr("Your desktop decides which application opens a type of file. Choose NotepadRR in its settings, or right-click a file in the file manager and choose Open With."))),
            #[cfg(target_os = "macos")]
            Page::FileAssociation => centered()
                .child(group("Default editor")
                    .child(tr("Choose which file extensions open in NotepadRR. Search by extension or language and check the current default app."))
                    .child(row().child(button("Manage file associations…")
                        .on_click(cx.listener(|p,_,_,_| finder::manage_associations(&p.definitions)))))
                    .child(tr("To switch back, use Finder → Get Info → Open with → Change All.")))
                .child(group("Finder context menu")
                     .child(if prefs.turkish && self.settings.finder_enabled {
                        "Etkin. Yeni dosya oluşturmak için klasörün boş alanına, NotepadRR ile açmak için bir metin dosyasına sağ tıklayın.".to_owned()
                    } else if prefs.turkish {
                        "Kapalı. Giriş Öğeleri ve Uzantılar bölümünde NotepadRR yanındaki ⓘ düğmesine tıklayıp Dosya Sağlayıcı'yı etkinleştirin.".to_owned()
                    } else if self.settings.finder_enabled {
                        format!("Enabled. Right-click a folder background for New File or a text file for Open with {}.", PRODUCT.trim())
                    } else {
                        format!("Off. In Login Items & Extensions, find {} (nrr) under By App. Click ⓘ and enable File Provider (Finder on earlier macOS versions).", PRODUCT.trim())
                    })
                    .child(row().child(button("Manage Finder Extensions…")
                        .on_click(cx.listener(|_,_,_,_| finder::manage_extension())))
                        .child(button("Refresh").on_click(cx.listener(|p,_,_,cx|p.refresh_finder_status(cx)))))),
            Page::Language if self.tabs.is_empty() => centered().child(tr("Open a document to choose its language.")),
            Page::Language => {
                let t = &self.tabs[self.active];
                let label = syntax::label(&t.editor.read(cx).language_name(), self.settings.prefs.turkish);
                centered().child(group("Language Menu").child(tr("Current document"))
                    .child(row().child(syntax::language_button(t,label,chrome::viewport(w).width < px(760.),cx)))
                    .when(cfg!(feature="syntax"), |p|p.child(row().child(button("Define your language…").on_click(cx.listener(|p,_,w,cx|p.design_language(w,cx)))))))
            }
            Page::Highlighting => panel
                .child(group("Highlight Matching Tags")
                    .child(check("Highlight matching tags", prefs.match_tags, Change::MatchTags(!prefs.match_tags)))
                    .child(check("Highlight tag attributes", prefs.tag_attributes, Change::TagAttributes(!prefs.tag_attributes))))
                .child(group("Smart Highlighting")
                    .child(check("Enable smart highlighting", prefs.smart_highlight, Change::SmartHighlight(!prefs.smart_highlight)))
                    .child(check("Highlight another view", prefs.smart_other, Change::SmartOther(!prefs.smart_other)))
                    .child(check("Use Find dialog settings", prefs.smart_use_find, Change::SmartUseFind(!prefs.smart_use_find)))
                    .when(!prefs.smart_use_find, |s| s
                        .child(check("Match case", prefs.smart_case, Change::SmartCase(!prefs.smart_case)))
                        .child(check("Match whole word only", prefs.smart_whole, Change::SmartWhole(!prefs.smart_whole))))),
            Page::Searching=>panel.child(group("When Find Dialog is Invoked")
                .child(check("Fill Find in Files directory from the active document",prefs.find_directory,Change::SeedFolder(!prefs.find_directory)))
                .child(check("Fill Find field with selected text",prefs.find_selection,Change::SeedSelection(!prefs.find_selection)))
                .child(check("Use word under caret when nothing is selected",prefs.find_word,Change::SeedWord(!prefs.find_word))))
                .child(check("Use monospaced font in Find dialog",prefs.find_mono,Change::MonoFind(!prefs.find_mono)))
                .child(check("Keep Find dialog open after Find All",prefs.find_stay_open,Change::KeepFind(!prefs.find_stay_open)))
                .child(check("Show one entry per matching line",prefs.one_result_per_line,Change::GroupHits(!prefs.one_result_per_line)))
                .child(check("Prefer disk over open documents in this window",prefs.prefer_disk,Change::PreferDisk(!prefs.prefer_disk)))
                .child(check("Purge for every search",prefs.purge_results,Change::PurgeResults(!prefs.purge_results)))
                .child(check("Word wrap long lines in results",prefs.wrap_results,Change::WrapResults(!prefs.wrap_results)))
                .child(group("Maximum Find All results")
                    .child(row().children([100,500,1000,5000].map(|n|option(match n {100=>"100",500=>"500",1000=>"1,000",_=>"5,000"},prefs.result_limit==n,Change::ResultLimit(n)))))),
            Page::Completion => panel.child(group("Auto-Completion")
                .child(check("Enable auto-completion on each input",prefs.auto_complete,Change::Completion(!prefs.auto_complete)))
                .child(pair().child(div().flex().flex_col().flex_1().min_w(px(207.))
                    .child(radio("Language keywords",prefs.completion_keywords&&!prefs.completion_words,Change::Sources(true,false)))
                    .child(radio("Word completion",!prefs.completion_keywords&&prefs.completion_words,Change::Sources(false,true)))
                    .child(radio("Keywords and words",prefs.completion_keywords&&prefs.completion_words,Change::Sources(true,true))))
                    .child(div().flex().flex_col().gap_1().child(tr("From character"))
                        .child(row().child(option("−",false,Change::Minimum(prefs.completion_min.saturating_sub(1).max(1))))
                            .child(div().w(px(22.)).text_center().child(prefs.completion_min.to_string()))
                            .child(option("+",false,Change::Minimum((prefs.completion_min+1).min(9))))))))
                .child(tr("Control-Space shows suggestions on demand."))
                .child(self.pair_panel(colors,cx)),
            Page::Directory | Page::Instances | Page::Delimiter | Page::Performance | Page::Cloud | Page::Engine | Page::Menus => panel.child(self.desktop_page(page,colors,cx)),
            Page::Misc => panel.child(group("File Status Auto-Detection")
                .child(check("Update unmodified files silently",prefs.auto_reload,Change::AutoReload(!prefs.auto_reload)))
                .when(prefs.auto_reload, |s| s.child(check("Scroll to the last line after update",prefs.reload_tail,Change::ReloadTail(!prefs.reload_tail))))
                .child(tr("Modified tabs keep your edits and show a warning.")))
                .child(group("Document Switcher")
                    .child(check("Show switcher on Control-Tab",prefs.switcher,Change::Switcher(!prefs.switcher)))
                    .child(check("Most recently used first",prefs.switcher_mru,Change::MostRecent(!prefs.switcher_mru))))
                .child(check("Preview documents on hover",prefs.tab_preview,Change::Preview(!prefs.tab_preview)))
                .child(check("Enable Save All confirmation",prefs.confirm_save_all,Change::Confirm(!prefs.confirm_save_all)))
                .child(self.desktop_page(page,colors,cx)),
            Page::Backup => panel.child(group("Session snapshot and periodic backup")
                .child(self.recovery.label().to_owned())
                .child(tr("Maximum interval during continuous editing"))
                .child(row().children([(1,"1 s"),(5,"5 s"),(10,"10 s"),(30,"30 s"),(60,"60 s")].map(|(n,label)|option(label,prefs.recovery_seconds==n,Change::CheckpointInterval(n)))))
                .child(row().child(button("Toggle local recovery…").on_click(cx.listener(|p,_,w,cx| p.toggle_recovery(w,cx))))))
                .child(tr("Recovery stores unsaved text locally. Turning it off removes the saved session."))
                .child(group("Backup on save")
                    .child(radio("None", !prefs.backup_on_save, Change::BackupOnSave(false,false)))
                    .child(radio("Simple backup",prefs.backup_on_save && prefs.simple_backup,Change::BackupOnSave(true,true)))
                    .child(radio("Verbose backup",prefs.backup_on_save && !prefs.simple_backup,Change::BackupOnSave(true,false)))
                    .child(tr("Simple keeps the previous version. Verbose keeps a dated copy on every save."))
                    .child(self.desktop_page(page,colors,cx))
                    .child(row().child(button("Show Backups in Finder").on_click(cx.listener(|p,_,_,cx|p.show_backups(cx)))))),
            Page::Print => {
                let print=prefs.printing;
                let update=Change::Printing;
                let font=|step:i8|update(PrintPrefs{font_size:print.font_size.saturating_add_signed(step).clamp(6,24),..print});
                let margin=|i:usize,step:i8|{
                    let mut next=print;
                    next.margins[i]=next.margins[i].saturating_add_signed(step).clamp(10,50);
                    update(next)
                };
                use rspad::recovery::preferences::PrintColor;
                panel.child(group("Color Options").children([
                    ("WYSIWYG", PrintColor::Wysiwyg),
                    ("Invert", PrintColor::Invert),
                    ("Black on white", PrintColor::BlackOnWhite),
                    ("No background color", PrintColor::NoBackground),
                ].map(|(name,color)|radio(name,print.color==color,update(PrintPrefs{color,..print})))))
                .child(group("Page layout")
                    .child(row().child(option("A4",!print.letter,update(PrintPrefs{letter:false,..print})))
                        .child(option("Letter",print.letter,update(PrintPrefs{letter:true,..print})))
                        .child(option("Portrait",!print.landscape,update(PrintPrefs{landscape:false,..print})))
                        .child(option("Landscape",print.landscape,update(PrintPrefs{landscape:true,..print}))))
                    .child(row().children(PRINT_FONTS.into_iter().enumerate().filter(|(i,name)|print.font==*i as u8||installed(name,cx)).map(|(i,name)|option(name,print.font==i as u8,update(PrintPrefs{font:i as u8,..print})))))
                    .child(row().child(tr("Font size")).child(option("−",false,font(-1)))
                        .child(div().w(px(42.)).text_center().child(format!("{} pt",print.font_size)))
                        .child(option("+",false,font(1))))
                    .child(check("Print formfeed as page break",print.form_feed,update(PrintPrefs{form_feed:!print.form_feed,..print})))
                    .child(check("Print line numbers",print.line_numbers,update(PrintPrefs{line_numbers:!print.line_numbers,..print}))))
                    .child(group("Margins (mm)").children([[0,1],[2,3]].map(|pair|
                        row().children(pair.map(|i|row().id(("print-margin",i)).flex_1().min_w(px(180.))
                            .child(div().w(px(62.)).child(tr(["Left","Right","Top","Bottom"][i])))
                            .child(option("−",false,margin(i,-1)))
                            .child(div().w(px(24.)).text_center().child(print.margins[i].to_string()))
                            .child(option("+",false,margin(i,1))))))))
                    .children([("Header",0),("Footer",3)].map(|(name,start)|group(name).child(row().children((start..start+3).map(|i|self.print_field(i,cx))))))
                    .when(print.fields.contains(&PrintField::Custom),|s|s.child("{file} · {path} · {date} · {time} · {page} · {pages}")
                        .child(row().child(button("Apply custom text").on_click(cx.listener(|p,_,w,cx|p.submit_fields(Page::Print,w,cx))))))
                    .child(row().child(option("Reset print settings",false,update(PrintPrefs::default()))))
                    .child(tr("These settings also apply to PDF export."))
            }
            Page::Style => panel
                .child(row().child(themes()).child(fonts()).child(size()))
                .child(self.token_panel(colors,compact_style,cx)),
            Page::Shortcuts => panel.child(self.shortcut_panel(colors,cx)),
        };
        let title = PAGES.iter().find(|(id, _)| *id == page).unwrap().1;
        if page == Page::Shortcuts {
            let body = div().flex().flex_col().gap_3().p_3().child(panel).child(
                div().flex().justify_end().child(
                    button("Close").on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))),
                ),
            );
            return Some(self.tool_card(title, 780., body, cx));
        }
        let styles = page == Page::Style;
        let (kind, compact, position) = if styles {
            (Panel::Styles, compact_style, self.settings.style_position)
        } else {
            (
                Panel::Preferences,
                chrome::viewport(w).width < px(if prefs.turkish { 740. } else { 690. }),
                self.settings.position,
            )
        };
        let sidebar = || {
            div()
                .id("preferences-sections")
                .track_scroll(&self.settings.sections_scroll)
                .flex()
                .flex_col()
                .p_1()
                .w(px(if prefs.turkish { 194. } else { 168. }))
                .flex_shrink_0()
                .overflow_y_scroll()
                .bg(rgb(bg))
                .border_1()
                .rounded_sm()
                .border_color(rgb(line))
                .children(sections().map(|&(id, label)| {
                    div()
                        .id(label)
                        .role(Role::Button)
                        .aria_label(tr(label))
                        .aria_selected(page == id)
                        .cursor_pointer()
                        .px_2()
                        .min_h(px(23.))
                        .flex_shrink_0()
                        .whitespace_normal()
                        .flex()
                        .items_center()
                        .rounded_sm()
                        .when(page == id, |s| s.bg(rgb(ink)).text_color(rgb(bg)))
                        .when(page != id, |s| s.hover(move |s| s.bg(rgb(line))))
                        .child(tr(label))
                        .on_click(cx.listener(move |p, _, w, cx| {
                            p.choose_page(id, w, cx);
                        }))
                }))
        };
        let bounds = panel_bounds(kind, chrome::viewport(w), compact, position);
        let card = div()
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .min_h_0()
            .flex()
            .flex_col()
            .rounded_lg()
            .overflow_hidden()
            .bg(rgb(bg))
            .border_1()
            .border_color(rgb(line))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(32.))
                    .flex_shrink_0()
                    .px_3()
                    .bg(rgb(soft))
                    .border_b_1()
                    .border_color(rgb(line))
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        div()
                            .id(if styles {
                                "style-title"
                            } else {
                                "preferences-title"
                            })
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .cursor_grab()
                            .child(tr(if styles { title } else { "Preferences" }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |p, ev: &MouseDownEvent, w, cx| {
                                    w.prevent_default();
                                    p.settings.grab = Some(ev.position - bounds.origin);
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .id(if styles {
                                "close-tool"
                            } else {
                                "close-preferences"
                            })
                            .role(Role::Button)
                            .aria_label(tr(if styles {
                                "Close dialog"
                            } else {
                                "Close preferences"
                            }))
                            .cursor_pointer()
                            .px_1()
                            .rounded_sm()
                            .hover(move |d| d.bg(rgb(line)))
                            .text_size(px(17.))
                            .child("×")
                            .on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .p(px(if styles {
                        12.
                    } else if compact {
                        6.
                    } else {
                        12.
                    }))
                    .gap_3()
                    .when(!styles && !compact, |s| s.child(sidebar()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .when(!styles && compact, |s| {
                                let pad = cx.weak_entity();
                                s.child(
                                    div().flex().flex_shrink_0().child(
                                        Button::new("preferences-page-picker")
                                            .small()
                                            .label(format!("{}  ▾", tr(title)))
                                            .dropdown_menu_with_anchor(
                                                Anchor::TopLeft,
                                                move |menu, _, _| {
                                                    sections().fold(
                                                        menu.min_w(px(210.))
                                                            .max_h(px(270.))
                                                            .scrollable(true),
                                                        |m, &(id, label)| {
                                                            let pad = pad.clone();
                                                            m.item(
                                                                PopupMenuItem::new(tr(label))
                                                                    .checked(page == id)
                                                                    .on_click(move |_, w, cx| {
                                                                        let _ = pad.update(
                                                                            cx,
                                                                            |p, cx| {
                                                                                p.choose_page(
                                                                                    id, w, cx,
                                                                                )
                                                                            },
                                                                        );
                                                                    }),
                                                            )
                                                        },
                                                    )
                                                },
                                            ),
                                    ),
                                )
                            })
                            .child(
                                div()
                                    .id(("settings-page", page as usize))
                                    .min_w_0()
                                    .overflow_x_scroll()
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .when(!styles, |s| s.p_2())
                                    .child(panel),
                            )
                            .when(!self.settings.feedback.is_empty(), |el| {
                                el.child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .max_h(px(60.))
                                        .id("preferences-feedback")
                                        .overflow_y_scroll()
                                        .child(i18n::message(
                                            &self.settings.feedback,
                                            prefs.turkish,
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .justify_center()
                                    .when(styles, |s| s.justify_end())
                                    .flex_shrink_0()
                                    .child(
                                        button("Close").w(px(84.)).text_center().on_click(
                                            cx.listener(|p, _, w, cx| p.close_tools(w, cx)),
                                        ),
                                    ),
                            ),
                    ),
            );
        // Track the whole overlay so fast moves outside the title bar keep dragging.
        Some(
            self.dialog_overlay(cx)
                .on_mouse_move(cx.listener(move |p, ev: &MouseMoveEvent, w, cx| {
                    let Some(delta) = p.settings.grab else { return };
                    if !ev.dragging() {
                        p.settings.grab = None;
                        return;
                    }
                    let origin = panel_bounds(
                        kind,
                        chrome::viewport(w),
                        compact,
                        Some(ev.position - delta),
                    )
                    .origin;
                    match kind {
                        Panel::Styles => p.settings.style_position = Some(origin),
                        Panel::Preferences => p.settings.position = Some(origin),
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|p, _, _, _| p.settings.grab = None),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|p, _, _, _| p.settings.grab = None),
                )
                .child(card)
                .into_any_element(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::{Change, Panel, Preferences, Settings, Typeface, panel_bounds, point, px, size};

    #[test]
    fn style_drag_keeps_the_grab_point_and_clamps_to_the_window() {
        let desktop = size(px(1200.), px(800.));
        let centered = panel_bounds(Panel::Styles, desktop, false, None);
        assert_eq!(centered.origin, point(px(210.), px(170.)));
        let grab = point(px(115.), px(15.));
        let pointer = point(px(263.), px(70.));
        let moved = panel_bounds(Panel::Styles, desktop, false, Some(pointer - grab));
        assert_eq!(moved.origin + grab, pointer);
        let edge = panel_bounds(
            Panel::Styles,
            desktop,
            false,
            Some(point(px(-99.), px(900.))),
        );
        assert_eq!(edge.origin, point(px(0.), px(340.)));
        let narrow = panel_bounds(
            Panel::Styles,
            size(px(440.), px(320.)),
            true,
            Some(moved.origin),
        );
        assert_eq!(narrow.size, size(px(416.), px(296.)));
        assert_eq!(narrow.origin, point(px(24.), px(24.)));
    }
    #[test]
    fn sidebar_positions_follow_the_visible_preferences_categories() {
        use super::{Page, sections};
        let pages = sections().map(|&(page, _)| page).collect::<Vec<_>>();
        assert_eq!(pages.first(), Some(&Page::General));
        assert_eq!(pages.last(), Some(&Page::Menus));
        assert!(!pages.contains(&Page::Style) && !pages.contains(&Page::Shortcuts));
        assert_eq!(pages.len(), 25);
    }

    #[test]
    fn preferences_drag_preserves_grab_point_and_stays_inside_resized_window() {
        let desktop = size(px(1200.), px(800.));
        let centered = panel_bounds(Panel::Preferences, desktop, false, None);
        assert_eq!(centered.origin, point(px(163.), px(177.)));
        let pointer = point(px(221.), px(191.));
        let grab = pointer - centered.origin;
        let moved_to = point(px(140.), px(120.));
        let moved = panel_bounds(Panel::Preferences, desktop, false, Some(moved_to - grab));
        assert_eq!(moved.origin + grab, moved_to);
        let edge = panel_bounds(
            Panel::Preferences,
            desktop,
            false,
            Some(point(px(-40.), px(980.))),
        );
        assert_eq!(edge.origin, point(px(0.), px(354.)));
        let small = panel_bounds(
            Panel::Preferences,
            size(px(440.), px(320.)),
            true,
            Some(moved.origin),
        );
        assert_eq!(small.size, size(px(416.), px(296.)));
        assert_eq!(small.origin, point(px(24.), px(24.)));
    }
    #[test]
    fn disabled_limit_survives_relaunch_until_reset() {
        let mut prefs: Preferences = serde_json::from_str(r#"{"large_limit_mib":32}"#).unwrap();
        assert_eq!(prefs.limit_field_mib(), 32);
        Change::Limit(0).apply(&mut prefs);
        let mut reopened: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(!reopened.restrict(64 << 20));
        assert_eq!(reopened.limit_field_mib(), 32);
        Change::Limit(reopened.limit_field_mib()).apply(&mut reopened);
        assert!(reopened.restrict(32 << 20));
        assert!(!reopened.restrict((32 << 20) - 1));
        Change::Reset.apply(&mut reopened);
        assert!(!reopened.restrict(64 << 20));
        assert_eq!(reopened.limit_field_mib(), 1);
    }

    #[test]
    fn preferences_follow_the_reference_order_and_reset_desktop_flags() {
        let labels = super::PAGES
            .iter()
            .take(24)
            .map(|p| p.1)
            .collect::<Vec<_>>();
        assert_eq!(
            labels,
            [
                "General",
                "Toolbar",
                "Tab Bar",
                "Editing 1",
                "Editing 2",
                "Dark Mode",
                "Margins/Border/Edge",
                "New Document",
                "Default Directory",
                "Recent Files History",
                "File Association",
                "Language",
                "Indentation",
                "Highlighting",
                "Print",
                "Searching",
                "Backup",
                "Auto-Completion",
                "Multi-Instance & Date",
                "Delimiter",
                "Performance",
                "Cloud & Link",
                "Search Engine",
                "MISC."
            ]
        );
        let mut prefs = Preferences::default();
        for change in [
            Change::Confirm(true),
            Change::ReverseDate(true),
            Change::Limit(2),
        ] {
            change.apply(&mut prefs);
        }
        assert!(prefs.confirm_save_all && prefs.reverse_date && prefs.restrict(2 << 20));
        Change::Reset.apply(&mut prefs);
        assert_eq!(prefs, Preferences::default());
    }

    #[test]
    fn language_indent_survives_global_changes_and_can_inherit_again() {
        let rust = super::Language::from_id("rust");
        let mut settings = Settings::default();
        settings.pending.extend([
            Change::Override(
                rust,
                Some(super::Indentation {
                    width: 3,
                    tabs: true,
                }),
            ),
            Change::Layout(super::TabLayout::Vertical),
        ]);
        let mut prefs = settings.loaded(Preferences::default());
        Change::Indent(6).apply(&mut prefs);
        Change::Tabs(false).apply(&mut prefs);
        let rs = super::tab_size(&prefs, "rust");
        assert_eq!((rs.tab_size, rs.hard_tabs), (3, true));
        assert_eq!(super::tab_size(&prefs, "text").tab_size, 6);
        assert_eq!(prefs.tab_layout, super::TabLayout::Vertical);
        Change::Override(rust, None).apply(&mut prefs);
        let rs = super::tab_size(&prefs, "rust");
        assert_eq!((rs.tab_size, rs.hard_tabs), (6, false));
        Change::Reset.apply(&mut prefs);
        assert_eq!(prefs, Preferences::default());
    }

    #[test]
    fn highlighting_and_symbols_merge_with_disk_settings_and_reset() {
        let mut settings = Settings::default();
        settings.pending.extend([
            Change::Symbols(7, true),
            Change::SmartOther(false),
            Change::SmartWhole(false),
            Change::TagAttributes(true),
        ]);
        let mut prefs = settings.loaded(Preferences {
            smart_case: true,
            font: Typeface::Monaco,
            ..Default::default()
        });
        assert!(prefs.smart_case && prefs.tag_attributes && prefs.whitespace);
        assert!(!prefs.smart_other && !prefs.smart_whole);
        assert_eq!(prefs.symbols, 7);
        assert_eq!(prefs.font, Typeface::Monaco);
        Change::Reset.apply(&mut prefs);
        assert_eq!(prefs, Preferences::default());
    }

    #[test]
    fn early_zoom_merges_with_disk_settings() {
        let mut settings = Settings::default();
        settings
            .pending
            .extend([Change::Zoom(1), Change::Zoom(1), Change::Numbers(false)]);
        let saved = Preferences {
            size: 15,
            font: Typeface::Courier,
            ..Default::default()
        };
        let merged = settings.loaded(saved);
        assert_eq!(merged.size, 17);
        assert_eq!(merged.font, Typeface::Courier);
        assert!(!merged.numbers);
        assert_eq!(settings.loaded(saved), saved);
    }

    #[test]
    fn size_reset_keeps_other_settings() {
        let mut prefs = Preferences::default();
        Change::Indent(8).apply(&mut prefs);
        Change::Tabs(true).apply(&mut prefs);
        Change::Zoom(4).apply(&mut prefs);
        Change::ResetSize.apply(&mut prefs);
        assert_eq!(prefs.size, Preferences::default().size);
        assert!(prefs.hard_tabs && prefs.indent == 8);
        Change::Reset.apply(&mut prefs);
        assert_eq!(prefs, Preferences::default());
    }
}
