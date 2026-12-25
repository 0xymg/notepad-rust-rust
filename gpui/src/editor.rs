#[cfg(test)]
mod bulk_edit;
mod column;
mod definitions;
mod edit_extras;
mod endings;
mod external;
use endings::Ending;
mod inspection;
#[cfg(target_os = "linux")]
pub(crate) mod linux;
use edit_extras::{Binary, Format, Paths, Stamp};
mod desktop;
mod file_actions;
mod frame;
mod history;
mod i18n;
mod native_menu;
mod panels;
mod views;
pub(crate) use desktop::route_files;
use file_actions::{Output, SaveMode, SaveResult};
#[cfg(feature = "diagnostics")]
pub(crate) mod probe;
mod savepoint;
mod shortcuts;
mod smart;
mod switcher;
mod symbols;
mod tags;
mod toolbar;
mod tools;
mod updates;
#[cfg(test)]
mod virtual_space;
mod welcome;
mod windows;
pub(super) use toolbar::EditorAssets;
mod chrome;
mod settings;
use settings::Change;
mod completion;
mod languages;
mod outline;
mod udl;
use rspad::recovery::preferences::UserLanguage;
#[cfg(feature = "syntax")]
mod lexical;
mod syntax;
mod transform;
mod workspace;
use rspad::recovery::Recent;
use workspace::{DragTab, Workspace};
mod bookmarks;
mod document_map;
mod documents;
mod find;
pub(crate) mod finder;
mod folders;
mod library;
mod lines;
mod macros;
mod monitor;
mod page_status;
mod paging;
mod panes;
mod projects;
use paging::Direction;
mod session;

pub(crate) enum WindowSource {
    Startup(Box<session::Startup>),
    Parent(Entity<Pad>),
}

pub(crate) fn prepare_startup(executor: &BackgroundExecutor) -> WindowSource {
    WindowSource::Startup(Box::new(session::Startup::begin(executor)))
}

use super::Quit;
use gpui_kit::component::input::{self, Editor, EditorState, InputEvent, TabSize};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rspad::document::Source;
use rspad::encoding::Encoding;
use std::path::PathBuf;

actions!(
    rspad,
    [
        ShowSettings,
        SearchInternet,
        ChangeEngine,
        CustomizeMenus,
        MoveToTrash,
        ShortDate,
        LongDate,
        CustomDate,
        CopyFilePath,
        CopyFileName,
        CopyDirectory,
        CopyAllNames,
        CopyAllPaths,
        PasteHtml,
        PasteRtf,
        CopyBinary,
        CutBinary,
        PasteBinary,
        PasteBinaryHex,
        CopyHexBinary,
        BeginSelect,
        BeginColumnSelect,
        Redact,
        Summary,
        HideLines,
        ShowAllLines,
        AlwaysOnTop,
        PostIt,
        ToggleReadOnly,
        LockAllTabs,
        UnlockAllTabs,
        SelectFindNext,
        SelectFindPrevious,
        VolatileNext,
        VolatilePrevious,
        EditLargeFile,
        ColumnEditor,
        CheckUpdates,
        ShowWindows,
        FirstTab,
        LastTab,
        MoveTabLeft,
        MoveTabRight,
        ShowStyles,
        ShowShortcuts,
        ToggleToolbar,
        ToggleWhitespace,
        ToggleNumbers,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        ChooseLanguage,
        DefineLanguage,
        ShowFunctionList,
        ToggleFolders,
        OpenFolder,
        ToggleMap,
        ToggleDocuments,
        ToggleResults,
        FindInResults,
        NextResult,
        PreviousResult,
        CompleteWord,
        SignatureHint,
        NextSignature,
        PreviousSignature,
        ExportNppSession,
        GoLine,
        RecentFiles,
        ReopenClosed,
        ReloadFile,
        LoadSession,
        RelinkSession,
        InstallCli,
        SaveSession,
        OpenWestern,
        OpenTurkish,
        Encode0,
        Encode1,
        Encode2,
        Encode3,
        Encode4,
        Encode5,
        LineDuplicate,
        LineDelete,
        LineUp,
        LineDown,
        LineAsc,
        LineDesc,
        LineNumeric,
        LineNumericDesc,
        LineUnique,
        LineNonblank,
        LineUpper,
        LineLower,
        LineLf,
        LineCrlf,
        LineCr,
        AutoDirection,
        LeftToRight,
        RightToLeft,
        NewTab,
        NewWindow,
        MoveNewWindow,
        MoveOtherWindow,
        CloneView,
        MoveToOtherView,
        RotateViews,
        Open,
        OpenLog,
        ToggleMonitoring,
        Save,
        SaveAs,
        SaveAll,
        SaveCopy,
        RenameFile,
        PrintDocument,
        PrintSelection,
        ExportSelectionPdf,
        PrintSettings,
        PrintNow,
        AboutNotepad,
        DebugInfo,
        ExportPdf,
        CloseTab,
        NextTab,
        PreviousTab,
        Fold,
        Unfold,
        Wrap,
        ToggleRecovery,
        FirstPage,
        PreviousPage,
        NextPage,
        LastPage,
        AdvancedFind,
        FindInFiles,
        FindInProjects,
        ProjectOne,
        ProjectTwo,
        ProjectThree,
        MarkDialog,
        ToggleMark,
        NextMark,
        PreviousMark,
        ClearChangeHistory,
        ClearMarks,
        InvertMarks,
        CopyMarked,
        CutMarked,
        PasteMarked,
        RemoveMarked,
        KeepMarked,
        ColumnCursors,
        NumberColumn,
        SplitView,
        SwitchPane,
        CompareTabs,
        RecordMacro,
        PlayMacro,
        RepeatMacro,
        SavedMacros,
        ClearMacro
    ]
);

const PRODUCT: &str = include_str!("../../PRODUCT_NAME");

pub fn register(cx: &mut App) {
    desktop::register(cx);
    // For the library's own buttons. See chrome::Hint for the others.
    gpui_kit::component::tooltip::TooltipDefaults::new()
        .with_show_delay(std::time::Duration::ZERO)
        .install(cx);
    // Every blink draws the window, and the graphics driver keeps 90 MiB for a
    // process that draws. The caret stays on after ten seconds without input.
    gpui_kit::component::Theme::global_mut(cx).cursor_blink =
        input::CursorBlink::default().with_idle_timeout(std::time::Duration::from_secs(10));
    let keys = [
        KeyBinding::new("cmd-shift-l", ShowWindows, None),
        KeyBinding::new("cmd-,", ShowSettings, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ResetZoom, None),
        KeyBinding::new("ctrl-space", CompleteWord, Some("Input && mode == editor")),
        KeyBinding::new("cmd-alt-j", ShowFunctionList, None),
        KeyBinding::new("cmd-alt-l", ChooseLanguage, None),
        KeyBinding::new("cmd-g", GoLine, None),
        KeyBinding::new("ctrl-f3", SelectFindNext, None),
        KeyBinding::new("ctrl-shift-f3", SelectFindPrevious, None),
        KeyBinding::new("ctrl-alt-f3", VolatileNext, None),
        KeyBinding::new("ctrl-alt-shift-f3", VolatilePrevious, None),
        KeyBinding::new("cmd-shift-o", RecentFiles, None),
        KeyBinding::new("cmd-shift-t", ReopenClosed, None),
        KeyBinding::new("cmd-shift-d", LineDuplicate, None),
        KeyBinding::new("cmd-shift-k", LineDelete, None),
        KeyBinding::new("alt-up", LineUp, None),
        KeyBinding::new("alt-down", LineDown, None),
        KeyBinding::new("cmd-shift-u", LineUpper, None),
        KeyBinding::new("cmd-alt-u", LineLower, None),
        KeyBinding::new("cmd-[", PreviousPage, None),
        KeyBinding::new("cmd-]", NextPage, None),
        KeyBinding::new("cmd-shift-y", ToggleMonitoring, None),
        KeyBinding::new("cmd-shift-b", FirstPage, None),
        KeyBinding::new("cmd-shift-e", LastPage, None),
        KeyBinding::new("cmd-shift-f", AdvancedFind, Some("Input")),
        KeyBinding::new("cmd-shift-f", AdvancedFind, None),
        KeyBinding::new("cmd-f2", ToggleMark, None),
        KeyBinding::new("f2", NextMark, None),
        KeyBinding::new("f4", NextResult, None),
        KeyBinding::new("shift-f4", PreviousResult, None),
        KeyBinding::new("shift-f2", PreviousMark, None),
        KeyBinding::new("cmd-alt-c", ColumnCursors, None),
        KeyBinding::new("cmd-shift-c", ColumnEditor, None),
        KeyBinding::new(
            "cmd-alt-up",
            PreviousSignature,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "cmd-alt-down",
            NextSignature,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new("cmd-alt-i", SignatureHint, Some("Input && mode == editor")),
        KeyBinding::new("cmd-shift-f11", views::FocusMode, None),
        KeyBinding::new("f12", PostIt, None),
        KeyBinding::new("ctrl-alt-h", HideLines, Some("Input && mode == editor")),
        KeyBinding::new(
            "cmd-/",
            transform::Edit(transform::Op::ToggleLineComment),
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "cmd-j",
            transform::Edit(transform::Op::JoinLines),
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "cmd-d",
            transform::Edit(transform::Op::Occurrence {
                all: false,
                case: true,
                whole: false,
            }),
            Some("Input && mode == editor"),
        ),
        KeyBinding::new("cmd-shift-i", find::IncrementalSearch, None),
        KeyBinding::new("cmd-alt-n", NumberColumn, None),
        KeyBinding::new("cmd-alt-2", SplitView, None),
        KeyBinding::new("cmd-alt-o", SwitchPane, None),
        KeyBinding::new("cmd-alt-d", CompareTabs, None),
        KeyBinding::new("f5", tools::RunCommand, None),
        KeyBinding::new("cmd-shift-m", SavedMacros, None),
        KeyBinding::new("cmd-alt-r", RecordMacro, None),
        KeyBinding::new("cmd-alt-p", PlayMacro, None),
        KeyBinding::new("escape", input::Escape, None),
        KeyBinding::new("cmd-n", NewTab, None),
        KeyBinding::new("cmd-shift-n", NewWindow, None),
        KeyBinding::new("cmd-o", Open, None),
        KeyBinding::new("cmd-s", Save, None),
        KeyBinding::new("cmd-shift-s", SaveAs, None),
        KeyBinding::new("cmd-alt-s", SaveAll, None),
        KeyBinding::new("cmd-p", PrintDocument, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("cmd-f", input::Search, None),
        KeyBinding::new("cmd-alt-f", input::Replace, None),
        KeyBinding::new("cmd-alt-[", Fold, None),
        KeyBinding::new("cmd-alt-]", Unfold, None),
        KeyBinding::new("cmd-alt-w", Wrap, None),
    ];
    #[cfg(target_os = "linux")]
    let keys = linux::keys(keys, cx);
    cx.bind_keys(keys);
    #[cfg(target_os = "linux")]
    linux::register(cx);
}

fn native_menus(items: Vec<Menu>, turkish: bool, cx: &mut App) {
    let tr = i18n::labels(turkish);
    let app_menu = Menu::new(PRODUCT.trim()).items([
        MenuItem::action(tr("About NotepadRR"), AboutNotepad),
        MenuItem::Separator,
        MenuItem::action(tr("Check for Updates…"), CheckUpdates),
        MenuItem::action(tr("Settings…"), ShowSettings),
        MenuItem::Separator,
        MenuItem::action(
            if turkish {
                format!("{} uygulamasından çık", PRODUCT.trim())
            } else {
                format!("Quit {}", PRODUCT.trim())
            },
            Quit,
        ),
    ]);
    native_menu::install(std::iter::once(app_menu).chain(items).collect(), cx);
}

#[derive(Default, Clone, Copy)]
struct ViewChecks {
    symbols: rspad::recovery::preferences::Preferences,
    outline: bool,
    folders: bool,
    map: bool,
    documents: bool,
    clipboard: bool,
    characters: bool,
    views: views::Options,
}

fn help_menu() -> Menu {
    Menu::new("Help").items([
        MenuItem::action("About NotepadRR", AboutNotepad),
        MenuItem::action("Debug Info…", DebugInfo),
        MenuItem::Separator,
        MenuItem::action("Check for Updates…", CheckUpdates),
    ])
}

fn settings_menu() -> Menu {
    Menu::new("Settings").items([
        MenuItem::action("Preferences…", ShowSettings),
        MenuItem::action("Edit Context Menus…", CustomizeMenus),
        MenuItem::action("Check for Updates…", CheckUpdates),
        MenuItem::action("Style Configurator…", ShowStyles),
        MenuItem::action("Shortcut Mapper…", ShowShortcuts),
        MenuItem::action("Import shortcuts.xml…", shortcuts::Transfer::Import),
        MenuItem::action("Validate shortcuts.xml…", shortcuts::Transfer::Validate),
        MenuItem::action("Export shortcuts.xml…", shortcuts::Transfer::Export),
        MenuItem::action("Install nrr Command…", InstallCli),
        MenuItem::Separator,
        MenuItem::action("Toggle Local Recovery…", ToggleRecovery),
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
struct OpenAs(Encoding);
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
struct ReopenAs(Encoding);
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
struct ConvertTo(Encoding);

fn encoding_items(
    include: impl Fn(Encoding) -> bool,
    action: impl Fn(Encoding) -> MenuItem,
) -> Vec<MenuItem> {
    let (mut main, mut iso, mut dos) = (Vec::new(), Vec::new(), Vec::new());
    for &enc in Encoding::ALL.iter() {
        if !include(enc) {
            continue;
        }
        let group = if enc.label().starts_with("ISO-8859-") {
            &mut iso
        } else if enc.label().starts_with("DOS-") {
            &mut dos
        } else {
            &mut main
        };
        group.push(action(enc));
    }
    for (name, items) in [("ISO-8859", iso), ("DOS", dos)] {
        if !items.is_empty() {
            main.push(MenuItem::submenu(Menu::new(name).items(items)));
        }
    }
    main
}

fn input_encoding_menu(name: &'static str, action: impl Fn(Encoding) -> MenuItem) -> MenuItem {
    // A BOM is always detected, even when the user requested a legacy decoder.
    MenuItem::submenu(Menu::new(name).items(encoding_items(|e| e != Encoding::Utf8Bom, action)))
}

fn encoding_menu(tab: Option<&Tab>) -> Menu {
    let source = tab.and_then(|t| t.file.as_ref()).map(Source::encoding);
    let output = tab.map(Tab::encoding);
    // Keep distinct action names for pre-existing custom shortcuts.
    Menu::new("Encoding").items([
        input_encoding_menu("Reopen with Encoding", |e| {
            MenuItem::action(e.label(), ReopenAs(e)).checked(
                source == Some(e.label()) || (e == Encoding::Utf8 && source == Some("UTF-8 BOM")),
            )
        }),
        MenuItem::Separator,
        MenuItem::action("Convert to UTF-8", Encode0).checked(output == Some("UTF-8")),
        MenuItem::action("Convert to UTF-8 BOM", Encode1).checked(output == Some("UTF-8 BOM")),
        MenuItem::action("Convert to UTF-16 LE", Encode2).checked(output == Some("UTF-16 LE")),
        MenuItem::action("Convert to UTF-16 BE", Encode3).checked(output == Some("UTF-16 BE")),
        MenuItem::submenu(Menu::new("Convert to Character Set").items(encoding_items(
            |e| e.is_legacy(),
            |e| {
                let item = match e {
                    Encoding::Western => MenuItem::action(e.label(), Encode4),
                    Encoding::Turkish => MenuItem::action(e.label(), Encode5),
                    _ => MenuItem::action(e.label(), ConvertTo(e)),
                };
                item.checked(output == Some(e.label()))
            },
        ))),
    ])
}

fn file_menu(has_document: bool, paged: bool) -> Menu {
    let mut items = vec![
        MenuItem::action("New Tab", NewTab),
        MenuItem::action("New Window", NewWindow),
        MenuItem::action("Open…", Open),
        MenuItem::action("Open Log…", OpenLog),
        MenuItem::action("Open Folder as Workspace…", OpenFolder),
        input_encoding_menu("Open with Encoding", |e| match e {
            Encoding::Western => MenuItem::action("Windows-1252…", OpenWestern),
            Encoding::Turkish => MenuItem::action("Windows-1254…", OpenTurkish),
            _ => MenuItem::action(format!("{}…", e.label()), OpenAs(e)),
        }),
        MenuItem::action("Recent Files…", RecentFiles),
        MenuItem::action("Reopen Closed Tab", ReopenClosed),
        MenuItem::action("Load Session…", LoadSession),
        MenuItem::action("Relink Session…", RelinkSession),
    ];
    if has_document {
        items.push(MenuItem::action("Reload from Disk", ReloadFile));
        if paged {
            items.push(MenuItem::action("Edit Large File", EditLargeFile));
        }
        items.extend([
            MenuItem::Separator,
            MenuItem::action("Save", Save),
            MenuItem::action("Save As…", SaveAs),
            MenuItem::action("Save a Copy As…", SaveCopy),
            MenuItem::action("Save All", SaveAll),
            MenuItem::action("Save Session…", SaveSession),
            MenuItem::action("Export Notepad++ Session…", ExportNppSession),
            MenuItem::action("Rename…", RenameFile),
            MenuItem::action("Open in Default Viewer", external::Viewer::Default),
            MenuItem::submenu(Menu::new("Open Containing Folder").items([
                MenuItem::action("Reveal in Finder", file_actions::Location::Finder),
                MenuItem::action("Open Folder in Finder", file_actions::Location::Folder),
                MenuItem::action("Open as Workspace", file_actions::Location::Workspace),
                MenuItem::action(
                    "Show Backups for This File",
                    file_actions::Location::Backups,
                ),
            ])),
            MenuItem::action("Move to Trash…", MoveToTrash),
            MenuItem::Separator,
            MenuItem::action("Export as PDF…", ExportPdf),
            MenuItem::action("Export Selection as PDF…", ExportSelectionPdf),
            MenuItem::action("Print Settings…", PrintSettings),
            MenuItem::action("Print…", PrintDocument),
            MenuItem::action("Print Selection…", PrintSelection),
            MenuItem::action("Print Now", PrintNow),
            MenuItem::Separator,
            MenuItem::action("Close Tab", CloseTab),
            MenuItem::action("Close All", windows::CloseGroup::All),
            windows::close_menu(),
            MenuItem::Separator,
            MenuItem::action("Toggle Local Recovery…", ToggleRecovery),
        ]);
    }
    // A Mac has it in the menu of the application.
    if cfg!(not(target_os = "macos")) {
        items.extend([
            MenuItem::Separator,
            MenuItem::action("Quit NotepadRR", Quit),
        ]);
    }
    Menu::new("File").items(items)
}

fn document_menus(
    selected: &str,
    tabs: &[Tab],
    active: usize,
    defs: &[UserLanguage],
    checks: ViewChecks,
    commands: &tools::Commands,
    library: &library::Library,
) -> Vec<Menu> {
    vec![
        file_menu(
            true,
            tabs.get(active).is_some_and(|t| {
                t.monitor.is_none() && t.file.as_ref().is_some_and(Source::read_only_page)
            }),
        ),
        Menu::new("Edit").items(
            [
                MenuItem::action("Undo", input::Undo),
                MenuItem::action("Redo", input::Redo),
                MenuItem::Separator,
                MenuItem::action("Cut", input::Cut),
                MenuItem::action("Copy", input::Copy),
                MenuItem::action("Paste", input::Paste),
                MenuItem::action("Select All", input::SelectAll),
                MenuItem::action("Begin/End Select", BeginSelect).checked(
                    tabs.get(active)
                        .is_some_and(|t| matches!(t.selection_anchor, Some((_, false)))),
                ),
                MenuItem::action("Begin/End Select in Column Mode", BeginColumnSelect).checked(
                    tabs.get(active)
                        .is_some_and(|t| matches!(t.selection_anchor, Some((_, true)))),
                ),
                MenuItem::action("Redact Selection █ (Shift: ●)", Redact),
                MenuItem::Separator,
                MenuItem::submenu(edit_extras::insert_menu()),
                MenuItem::submenu(edit_extras::paths_menu()),
                MenuItem::submenu(edit_extras::special_menu()),
                MenuItem::Separator,
                MenuItem::action("Complete Word", CompleteWord),
                MenuItem::action("Function Parameters", SignatureHint),
                MenuItem::action("Function Parameters Previous Hint", PreviousSignature),
                MenuItem::action("Function Parameters Next Hint", NextSignature),
                MenuItem::action("Clipboard History", panels::ToggleClipboardHistory)
                    .checked(checks.clipboard),
                MenuItem::action("Character Panel", panels::ToggleCharacterPanel)
                    .checked(checks.characters),
                MenuItem::action("Column Editor…", ColumnEditor),
                MenuItem::submenu(edit_extras::lock_menu(
                    tabs.get(active).is_some_and(|t| t.read_only),
                )),
                MenuItem::Separator,
            ]
            .into_iter()
            .chain(transform::editing_items()),
        ),
        Menu::new("Search").items(
            [
                MenuItem::action("Search on Internet", SearchInternet),
                MenuItem::action("Change Search Engine…", ChangeEngine),
                MenuItem::Separator,
                MenuItem::action("Go to Line…", GoLine),
                MenuItem::action("Find", input::Search),
                MenuItem::action("Replace", input::Replace),
                MenuItem::action("Advanced Find…", AdvancedFind),
                MenuItem::action("Select and Find Next", SelectFindNext),
                MenuItem::action("Select and Find Previous", SelectFindPrevious),
                MenuItem::action("Find (Volatile) Next", VolatileNext),
                MenuItem::action("Find (Volatile) Previous", VolatilePrevious),
                MenuItem::action("Incremental Search", find::IncrementalSearch),
                MenuItem::action("Find Characters in Range…", find::CharacterRange),
                MenuItem::action("Find in Files…", FindInFiles),
                MenuItem::action("Find in Projects…", FindInProjects),
                MenuItem::action("Mark…", MarkDialog),
                MenuItem::Separator,
                MenuItem::action("Search Results Window", ToggleResults),
                MenuItem::action("Find in Search Results…", FindInResults),
                MenuItem::action("Next Search Result", NextResult),
                MenuItem::action("Previous Search Result", PreviousResult),
                MenuItem::Separator,
                MenuItem::submenu(bookmarks::menu()),
                MenuItem::submenu(history::menu()),
            ]
            .into_iter()
            .chain(transform::selection_items())
            .chain(find::search_mark_menus()),
        ),
        Menu::new("View").items([
            external::browsers(),
            MenuItem::action("Automatic Text Direction", AutoDirection)
                .checked(tabs.get(active).is_some_and(|t| t.rtl.is_none())),
            MenuItem::action("Text Direction LTR", LeftToRight)
                .checked(tabs.get(active).is_some_and(|t| t.rtl == Some(false))),
            MenuItem::action("Text Direction RTL", RightToLeft)
                .checked(tabs.get(active).is_some_and(|t| t.rtl == Some(true))),
            MenuItem::Separator,
            MenuItem::action("Always on Top", AlwaysOnTop).checked(checks.views.top),
            MenuItem::action("Post-It Mode", PostIt).checked(checks.views.post_it),
            #[cfg(target_os = "linux")]
            MenuItem::action("Full Screen", linux::ToggleFullScreen),
            MenuItem::action("Summary…", Summary),
            MenuItem::Separator,
            MenuItem::action("Hide Lines", HideLines),
            MenuItem::action("Show All Lines", ShowAllLines),
            MenuItem::Separator,
            MenuItem::action("Increase Font Size", ZoomIn),
            MenuItem::action("Decrease Font Size", ZoomOut),
            MenuItem::action("Reset Font Size", ResetZoom),
            MenuItem::Separator,
            MenuItem::submenu(Menu::new("Project").items([
                MenuItem::action("Project Panel 1", ProjectOne),
                MenuItem::action("Project Panel 2", ProjectTwo),
                MenuItem::action("Project Panel 3", ProjectThree),
            ])),
            MenuItem::action("Folder as Workspace", ToggleFolders).checked(checks.folders),
            MenuItem::action("Document Map", ToggleMap).checked(checks.map),
            MenuItem::action("Document List", ToggleDocuments).checked(checks.documents),
            MenuItem::action("Function List", ShowFunctionList).checked(checks.outline),
            MenuItem::action("Toggle Toolbar", ToggleToolbar),
            MenuItem::action("Toggle Line Numbers", ToggleNumbers),
            symbols::menu(checks.symbols),
            MenuItem::Separator,
            MenuItem::action("Split or Join Editors", SplitView),
            MenuItem::action("Move to Other View", MoveToOtherView),
            MenuItem::action("Clone to Other View", CloneView),
            MenuItem::action("Rotate Views", RotateViews),
            MenuItem::action("Focus Other Editor", SwitchPane),
            MenuItem::action("Compare Editors", CompareTabs),
            MenuItem::Separator,
            MenuItem::action("Distraction Free Mode", views::FocusMode).checked(checks.views.focus),
            views::sync_menu(checks.views),
            views::level_menu(false),
            views::level_menu(true),
            MenuItem::action("Fold All", Fold),
            MenuItem::action("Unfold All", Unfold),
            MenuItem::action("Toggle Word Wrap", Wrap),
            MenuItem::Separator,
            MenuItem::action("Monitoring (tail -f)", ToggleMonitoring)
                .checked(tabs.get(active).is_some_and(|t| t.monitor.is_some())),
            MenuItem::action("First Page", FirstPage),
            MenuItem::action("Previous Page", PreviousPage),
            MenuItem::action("Next Page", NextPage),
            MenuItem::action("Last Page", LastPage),
        ]),
        Menu::new("Format").items([
            MenuItem::action("Uppercase", LineUpper),
            MenuItem::action("Lowercase", LineLower),
            MenuItem::action("Proper Case", transform::Edit(transform::Op::Proper(true))),
            MenuItem::action(
                "Proper Case (blend)",
                transform::Edit(transform::Op::Proper(false)),
            ),
            MenuItem::action(
                "Sentence case",
                transform::Edit(transform::Op::Sentence(true)),
            ),
            MenuItem::action(
                "Sentence case (blend)",
                transform::Edit(transform::Op::Sentence(false)),
            ),
            MenuItem::action("Invert Case", transform::Edit(transform::Op::Invert)),
            MenuItem::action("Random Case", transform::Edit(transform::Op::RandomCase)),
            MenuItem::Separator,
            MenuItem::action("Convert to LF", LineLf),
            MenuItem::action("Convert to CRLF", LineCrlf),
            MenuItem::action("Convert to CR (Classic Mac)", LineCr)
                .checked(tabs.get(active).is_some_and(|t| t.classic_mac)),
        ]),
        encoding_menu(tabs.get(active)),
        syntax::language_menu(selected, defs),
        Menu::new("Lines").items(
            [
                MenuItem::action("Duplicate Lines", LineDuplicate),
                MenuItem::action("Delete Lines", LineDelete),
                MenuItem::action("Move Lines Up", LineUp),
                MenuItem::action("Move Lines Down", LineDown),
                MenuItem::Separator,
                MenuItem::action("Sort A to Z", LineAsc),
                MenuItem::action("Sort Z to A", LineDesc),
                MenuItem::action("Sort Numbers Ascending", LineNumeric),
                MenuItem::action("Sort Numbers Descending", LineNumericDesc),
                MenuItem::submenu(transform::sort_menu()),
                MenuItem::action(
                    "Reverse Line Order",
                    transform::Edit(transform::Op::Reverse),
                ),
                MenuItem::action("Remove Duplicate Lines", LineUnique),
                MenuItem::action(
                    "Remove Consecutive Duplicate Lines",
                    transform::Edit(transform::Op::DedupAdjacent),
                ),
                MenuItem::action(
                    "Remove Empty Lines",
                    transform::Edit(transform::Op::Nonempty),
                ),
                MenuItem::action("Remove Blank Lines", LineNonblank),
                MenuItem::submenu(transform::trim_menu()),
                MenuItem::Separator,
                MenuItem::action("Toggle Bookmark", ToggleMark),
                MenuItem::action("Next Bookmark", NextMark),
                MenuItem::action("Previous Bookmark", PreviousMark),
                MenuItem::action("Clear Bookmarks", ClearMarks),
                MenuItem::Separator,
                MenuItem::action("Add Column Cursors", ColumnCursors),
                MenuItem::action("Insert Column Numbers", NumberColumn),
            ]
            .into_iter()
            .chain(transform::line_items()),
        ),
        tools::menu(),
        library.menu(),
        tools::run_menu(commands),
        settings_menu(),
        windows::menu(tabs, active),
        help_menu(),
    ]
}

enum OpenMode {
    Text(String),
    GoTo((u32, u32)),
    Log,
}

struct Tab {
    monitor: Option<monitor::Monitor>,
    editor: Entity<EditorState>,
    file: Option<Source>,
    title: String,
    pinned: bool,
    session_view: Option<usize>,
    tab_color: Option<u8>,
    read_only: bool,
    history: history::Shared,
    selection_anchor: Option<(usize, bool)>,
    occurrence_session: Option<transform::OccurrenceSession>,
    highlights: find::Highlights,
    smart: smart::Layers,
    revision: u64,
    savepoint: savepoint::Savepoint,
    output_encoding: Option<String>,
    classic_mac: bool,
    rtl: Option<bool>,
    manual_language: Option<SharedString>,
    external: Option<&'static str>,
    wrap: bool,
    saving: bool,
    reading: bool,
    marks: input::GutterDecorationCollection,
    _changes: Subscription,
    _edits: Subscription,
    _cursor: Subscription,
}
impl Tab {
    /// Call after replacing the buffer with contents from disk.
    fn mark_replaced(&mut self, cx: &App) {
        let contents = self.editor.read(cx).nrr_content_state();
        self.savepoint.replaced(&mut self.revision, contents);
    }

    fn dirty(&self) -> bool {
        self.savepoint.dirty(self.revision)
    }
}
pub struct Pad {
    handle: AnyWindowHandle,
    tabs: Vec<Tab>,
    follow: Option<Task<()>>,
    page_status: page_status::Status,
    active: usize,
    counter: u32,
    status: String,
    open_request: u64,
    recovery: session::Recovery,
    updates: updates::State,
    find: Option<find::Panel>,
    selected_find: Option<String>,
    results: find::Results,
    result_copy: Option<Task<()>>,
    smart: smart::State,
    projects: projects::Projects,
    folders: folders::Folders,
    map: Option<document_map::Map>,
    documents: documents::Documents,
    writing_files: bool,
    panes: panes::Panes,
    tool: Option<tools::Tool>,
    commands: tools::Commands,
    panels: panels::Panels,
    views: views::State,
    tape: macros::Tape,
    library: library::Library,
    workspace: Workspace,
    picker: Option<syntax::Picker>,
    definitions: Vec<UserLanguage>,
    language_error: Option<String>,
    designer: Option<udl::Designer>,
    outline: Option<outline::Panel>,
    tab_scroll: ScrollHandle,
    secondary_scroll: ScrollHandle,
    switcher: switcher::State,
    command_scroll: ScrollHandle,
    command_bar: Option<Entity<toolbar::CommandBar>>,
    frame: frame::Frame,
    manager: Option<windows::Manager>,
    column: Option<column::Panel>,
    shortcuts: shortcuts::Mapper,
    welcome_focus: FocusHandle,
    dialog_focus: FocusHandle,
    results_focus: FocusHandle,
    settings: settings::Settings,
}

impl Pad {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>, source: WindowSource) -> Self {
        let frame = frame::Frame::new(window, cx);
        let settings = settings::Settings::default();
        settings.sync_theme(window, cx);
        cx.observe_window_activation(window, |pad, w, cx| {
            if w.is_window_active() {
                pad.frame.dirty = true;
                cx.notify();
                pad.refresh_finder_status(cx);
            }
        })
        .detach();
        cx.observe_window_appearance(window, |pad, w, cx| {
            pad.settings.sync_theme(w, cx);
            cx.notify();
        })
        .detach();
        let mut pad = Self {
            handle: window.window_handle(),
            tabs: vec![],
            follow: None,
            page_status: Default::default(),
            active: 0,
            counter: 0,
            status: String::new(),
            open_request: 0,
            recovery: session::Recovery::default(),
            updates: updates::State::default(),
            find: None,
            selected_find: None,
            results: Default::default(),
            result_copy: None,
            smart: Default::default(),
            projects: projects::Projects::default(),
            folders: Default::default(),
            map: None,
            documents: Default::default(),
            writing_files: false,
            panes: panes::Panes::default(),
            tool: None,
            commands: tools::Commands::new(),
            panels: panels::Panels::new(cx),
            views: Default::default(),
            tape: macros::Tape::default(),
            library: library::Library::default(),
            workspace: Workspace::default(),
            picker: None,
            definitions: vec![],
            language_error: None,
            designer: None,
            outline: None,
            tab_scroll: ScrollHandle::new(),
            secondary_scroll: ScrollHandle::new(),
            switcher: Default::default(),
            command_scroll: ScrollHandle::new(),
            command_bar: None,
            frame,
            manager: None,
            column: None,
            shortcuts: shortcuts::Mapper::default(),
            welcome_focus: cx.focus_handle(),
            dialog_focus: cx.focus_handle(),
            results_focus: cx.focus_handle(),
            settings,
        };
        pad.show_welcome(window, cx);
        pad.attach(window, cx);
        match source {
            WindowSource::Parent(parent) => {
                let from = parent.read(cx);
                let prefs = from.settings.prefs;
                pad.recovery = from.recovery.additional();
                pad.settings.extra = from.settings.extra.clone();
                pad.definitions = from.definitions.clone();
                pad.shortcuts = from.shortcuts.additional();
                pad.commands = from.commands.clone();
                pad.workspace.recent = from.workspace.recent.clone();
                pad.counter = from.counter;
                let library = from.library.additional();
                pad.restore_settings(Ok(prefs), window, cx);
                // A redundant asynchronous List makes the destination busy just
                // as Move Tab to New Window tries to attach the document.
                if let Some(library) = library {
                    pad.library = library;
                    pad.bind_macro_shortcuts(cx);
                } else {
                    pad.load_macro_library(cx);
                }
            }
            WindowSource::Startup(startup) => pad.restore(*startup, window, cx),
        }
        Self::watch_file(window, cx);
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            view.update(cx, |this, cx| this.confirm_close(w, cx))
                .unwrap_or(true)
        });
        pad
    }

    fn insert(
        &mut self,
        file: Option<Source>,
        value: impl Into<endings::Builder>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = value.into();
        let blank = file.is_none();
        let new_doc = blank && value.is_empty();
        let mode = new_doc.then(|| self.settings.prefs.new_language.id());
        self.insert_with_mode(file, value, mode, window, cx);
        if new_doc {
            use rspad::recovery::preferences::NewEnding;
            let tab = &mut self.tabs[self.active];
            let ending = self.settings.prefs.new_ending;
            tab.classic_mac = ending == NewEnding::Cr;
            tab.editor.update(cx, |state, cx| {
                state.nrr_set_classic_mac(tab.classic_mac, cx);
                state.nrr_set_crlf(ending == NewEnding::Crlf);
            });
        }
        if blank {
            self.apply_blank_defaults(window, cx);
        }
    }

    // A single new document that was never edited. The next file takes its place.
    fn blank(&self) -> bool {
        matches!(self.tabs.as_slice(), [tab] if tab.file.is_none()
            && !tab.pinned
            && !tab.saving
            && tab.revision == 0)
    }

    fn apply_blank_defaults(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.tabs[self.active];
        let prefs = self.settings.prefs;
        t.output_encoding =
            (prefs.new_encoding.label() != "UTF-8").then(|| prefs.new_encoding.label().to_owned());
        if t.wrap != prefs.new_wrap {
            t.wrap = prefs.new_wrap;
            t.editor
                .update(cx, |state, cx| state.set_soft_wrap(t.wrap, w, cx));
        }
    }

    fn insert_with_mode(
        &mut self,
        file: Option<Source>,
        value: endings::Builder,
        manual: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = if let Some(source) = &file {
            source
                .path()
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            self.counter = self
                .peers(cx)
                .iter()
                .map(|p| p.read(cx).counter)
                .fold(self.counter, u32::max)
                .saturating_add(1);
            format!("Untitled {}.txt", self.counter)
        };
        let paged = file.as_ref().and_then(Source::page).is_some();
        let (text, classic_mac) = value.finish(paged);
        let manual_language = manual
            .filter(|id| {
                *id != languages::AUTO
                    && (languages::mode(id).is_some() || udl::find(&self.definitions, id).is_some())
            })
            .map(|s| SharedString::from(s.to_owned()));
        let lang = udl::resolve(
            &self.definitions,
            file.as_ref().map(Source::path),
            &languages::header(&text),
            manual_language.as_deref(),
            paged || (self.settings.prefs.limit_syntax && self.settings.prefs.restrict(text.len())),
        );
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(lang.clone())
                .tab_size(settings::tab_size(&self.settings.prefs, &lang))
                .wrapping_indent(self.settings.wrap_indent())
                .scroll_beyond_last_line((!self.settings.prefs.scroll_beyond).then_some(0))
                .line_number(self.settings.prefs.numbers)
                .show_whitespaces(self.settings.prefs.whitespace)
                .smart_indent(self.settings.prefs.smart_indent)
                .indent_guides(self.settings.prefs.indent_guides)
                .active_line_only_when_focused(self.settings.prefs.focused_line)
                .soft_wrap(false)
                .nrr_default_text(text);
            state.nrr_set_palette(settings::styles::widget_colors);
            state.nrr_set_display(
                self.settings.prefs.caret_width,
                self.settings.prefs.edge_column,
                self.settings.prefs.virtual_space,
                cx,
            );
            state.nrr_set_symbols(self.settings.prefs.symbols, classic_mac, cx);
            #[cfg(feature = "syntax")]
            state.set_highlighter_factory(lexical::for_language(&self.definitions, &lang), cx);
            completion::configure(
                &mut state,
                &lang,
                &self.definitions,
                self.settings.prefs,
                paged,
                file.as_ref().map(Source::path),
            );
            state
        });
        if file.as_ref().is_some_and(Source::read_only_page) {
            editor.update(cx, |state, cx| state.set_readonly(true, cx));
        }
        let history = history::Shared::default();
        let marks = editor.update(cx, |state, cx| {
            state.nrr_change_marker(history::marker(&history));
            state.create_gutter_decorations_collection(vec![], cx)
        });
        let highlights = editor.update(cx, find::Highlights::new);
        let smart = editor.update(cx, smart::Layers::new);
        let (edits, changes, cursor) = Self::subscriptions(&editor, window, cx);
        let mut savepoint = savepoint::Savepoint::default();
        savepoint.opened(0, editor.read(cx).nrr_content_state());
        self.tabs.push(Tab {
            monitor: None,
            _cursor: cursor,
            marks,
            editor,
            file,
            title,
            pinned: false,
            session_view: None,
            tab_color: None,
            read_only: false,
            history,
            selection_anchor: None,
            occurrence_session: None,
            highlights,
            smart,
            revision: 0,
            savepoint,
            output_encoding: None,
            classic_mac,
            rtl: None,
            manual_language,
            external: None,
            saving: false,
            reading: false,
            wrap: false,
            _changes: changes,
            _edits: edits,
        });
        self.select(self.tabs.len() - 1, window, cx);
    }

    fn subscriptions(
        editor: &Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Subscription, Subscription, Subscription) {
        let edits = cx.subscribe_in(
            editor,
            window,
            |pad, buffer, event: &input::InputEditsEvent, w, cx| {
                if let Some(t) = pad.tabs.iter_mut().find(|t| t.editor == *buffer)
                    && !t.file.as_ref().is_some_and(Source::read_only_page)
                {
                    let mut history = t.history.borrow_mut();
                    for [start, old_end, new_end] in event.nrr_rows() {
                        history.edit(start, old_end, new_end);
                    }
                }
                pad.mirror_edits(buffer.entity_id(), event, w, cx);
                pad.capture_edits(buffer.entity_id(), event, cx);
            },
        );
        let mut prior_size = editor.read(cx).text().len();
        let changes = cx.subscribe_in(
            editor,
            window,
            move |this, buffer, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Focus)
                    && this.panes.split()
                    && this.panes.review.is_none()
                    && buffer.focus_handle(cx).is_focused(w)
                    && let Some(i) = this.tabs.iter().position(|t| t.editor == *buffer)
                    && this.active != i
                {
                    this.select(i, w, cx);
                }

                if matches!(event, InputEvent::Change)
                    && let Some(t) = this.tabs.iter_mut().find(|t| t.editor == *buffer)
                {
                    if t.file.as_ref().is_some_and(Source::read_only_page) {
                        return;
                    }
                    let size = buffer.read(cx).text().len();
                    let prefs = this.settings.prefs;
                    if prefs.restrict(prior_size) != prefs.restrict(size) {
                        t.refresh_language(&this.definitions, prefs, true, cx);
                    }
                    prior_size = size;
                    let contents = buffer.read(cx).nrr_content_state();
                    if t.savepoint.edited(&mut t.revision, contents) {
                        // Every line matches the saved file again.
                        let mut history = t.history.borrow_mut();
                        let generation = history.generation();
                        history.saved_through(generation);
                    }
                    if t.selection_anchor.take().is_some() {
                        this.frame.dirty = true;
                    }
                    if !t.read_only
                        && this
                            .tabs
                            .get(this.active)
                            .is_some_and(|tab| tab.editor == *buffer)
                    {
                        this.refresh_signature(buffer, w, cx);
                    }
                    this.status.clear();
                    this.schedule(cx);
                    cx.notify();
                }
            },
        );
        let mut last_map_view = None;
        let mut last_cursor = (editor.read(cx).cursor(), editor.read(cx).selected_range());
        let cursor = cx.observe(editor, move |pad, buffer, cx| {
            pad.sync_scroll(&buffer, cx);
            let state = buffer.read(cx);
            let current = (state.cursor(), state.selected_range());
            let map_view = pad.map.as_ref().map(|_| {
                (
                    state.scroll_y_f64(),
                    state.display_map().display_row_count(),
                )
            });
            if current != last_cursor || map_view != last_map_view {
                last_map_view = map_view;
                if !current.1.is_empty()
                    && pad
                        .tabs
                        .get(pad.active)
                        .is_some_and(|t| t.editor == buffer && t.following())
                {
                    pad.pause_monitor(cx);
                }
                last_cursor = current;
                if pad
                    .tabs
                    .get(pad.active)
                    .is_some_and(|tab| tab.editor == buffer)
                {
                    cx.notify();
                }
            }
        });
        (edits, changes, cursor)
    }

    fn select(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let next = self.tabs[index].editor.entity_id();
        let old = self
            .tabs
            .get(self.active)
            .map_or(next, |t| t.editor.entity_id());
        if old != next {
            self.close_incremental_search(cx);
            self.stop_recording();
        }
        self.dismiss_tools();
        self.panes.select(old, next);
        self.panes.sync_viewports(cx);
        self.active = index;
        self.frame.dirty = true;
        self.reveal_current_tab();
        self.status.clear();
        let tab = &self.tabs[index];
        w.set_window_title(&format!("{} — {}", tab.title, PRODUCT.trim()));
        w.set_document_path(tab.file.as_ref().map(Source::path));
        tab.editor.focus_handle(cx).focus(w, cx);
        self.follow_active(w, cx);
        self.schedule(cx);
        cx.notify();
    }

    fn choose(&mut self, hint: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        self.choose_mode(OpenMode::Text(hint.to_owned()), w, cx)
    }
    fn choose_mode(&mut self, mode: OpenMode, w: &mut Window, cx: &mut Context<Self>) {
        let directory = self.settings.extra.folder(
            self.tabs
                .get(self.active)
                .and_then(|t| t.file.as_ref())
                .map(Source::path),
        );
        #[cfg(not(target_os = "linux"))]
        let dialog = external::choose(directory.as_deref());
        #[cfg(target_os = "linux")]
        let dialog = linux::choose(directory.as_deref(), cx);
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Some(path)) = dialog.recv().await {
                let _ =
                    view.update_in(cx, |p, w, cx| p.load_task(path, mode, None, w, cx).detach());
            }
        })
        .detach();
    }

    fn open(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.open_at(path, None, w, cx);
    }

    fn open_at(
        &mut self,
        path: PathBuf,
        hit: Option<rspad::search::Hit>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_file(path, String::new(), hit, w, cx)
    }
    fn load_file(
        &mut self,
        path: PathBuf,
        hint: String,
        hit: Option<rspad::search::Hit>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_task(path, OpenMode::Text(hint), hit, w, cx)
            .detach();
    }

    fn load_task(
        &mut self,
        path: PathBuf,
        mode: OpenMode,
        hit: Option<rspad::search::Hit>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        if self.replacing(cx) {
            self.status = "Wait for replacement to finish".into();
            cx.notify();
            return Task::ready(());
        }
        let log = matches!(mode, OpenMode::Log);
        let location = if let OpenMode::GoTo(pos) = mode {
            Some(pos)
        } else {
            None
        };
        if self.focus_existing(&path, hit.as_ref(), log, location, cx) {
            return Task::ready(());
        }
        self.open_request += 1;
        let request = self.open_request;
        let current = |pad: &Pad| {
            pad.tabs
                .get(pad.active)
                .map(|t| (t.editor.entity_id(), t.revision))
        };
        let initial = current(self);
        self.status = "Opening…".into();
        cx.notify();
        let load = cx.background_spawn(async move {
            match mode {
                OpenMode::Text(hint) => Source::open_with_hint(&path, &hint),
                OpenMode::GoTo(_) => Source::open_editor(&path),
                OpenMode::Log => {
                    rspad::document::monitor::Tail::open(&path).map(|t| (t.source, t.text))
                }
            }
            // The window has less to do once the text is in the editor's form.
            .map(|(source, text)| (source, endings::Builder::from(text)))
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = load.await;
            let _ = view.update_in(cx, |p, w, cx| {
                if p.open_request != request {
                    return;
                }
                let active = p.active;
                let unchanged = current(p) == initial;
                match result {
                    Ok((source, text)) => {
                        if p.replacing(cx)
                            || p.focus_existing(source.path(), hit.as_ref(), log, location, cx)
                        {
                            p.status.clear();
                            cx.notify();
                            return;
                        }
                        p.remember(Recent::from(&source), cx);
                        if let Some(i) = p.tabs.iter().position(|t| {
                            t.file.as_ref().is_some_and(|s| s.path() == source.path())
                        }) {
                            if unchanged {
                                p.select(i, w, cx);
                                if log && p.tabs[i].monitor.is_none() {
                                    p.toggle_monitor(w, cx);
                                }
                                if let Some(pos) = location {
                                    p.terminal_goto(pos, w, cx);
                                }
                                if let Some(hit) = &hit {
                                    p.highlight_hit(hit, w, cx);
                                }
                            }
                            return;
                        }
                        if unchanged && p.blank() {
                            p.stop_recording();
                            p.panes = Default::default();
                            p.tabs.clear()
                        }
                        p.insert(Some(source), text, w, cx);
                        if log {
                            p.begin_monitor(None, w, cx);
                        }
                        if !unchanged {
                            p.select(active, w, cx)
                        } else if let Some(pos) = location {
                            p.terminal_goto(pos, w, cx);
                        } else if let Some(hit) = &hit {
                            p.highlight_hit(hit, w, cx);
                        }
                    }
                    Err(e) => {
                        p.status = if e == "Unknown encoding" {
                            "Choose File → Open with Encoding".into()
                        } else {
                            e
                        };
                        cx.notify()
                    }
                }
            });
        })
    }

    fn save(&mut self, mode: SaveMode, w: &mut Window, cx: &mut Context<Self>) {
        self.save_then(self.active, mode, None, w, cx);
    }

    fn save_then(
        &mut self,
        index: usize,
        mode: SaveMode,
        batch: Option<windows::Batch>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.replacing(cx) {
            return;
        }
        let t = &mut self.tabs[index];
        if t.saving || t.reading {
            return;
        }
        if t.read_only && mode != SaveMode::Copy {
            self.status = "Unlock this tab before saving, or use Save a Copy As".into();
            cx.notify();
            return;
        }
        if t.file.as_ref().is_some_and(Source::editing_window) && mode != SaveMode::Save {
            self.status = "Use Save to write the edited range to the original file".into();
            cx.notify();
            return;
        }
        if t.file.as_ref().is_some_and(Source::read_only_page) {
            self.status = "Paged files are read-only".into();
            cx.notify();
            return;
        }
        let encoding = t.encoding().to_owned();
        let classic_mac = t.classic_mac;
        let buffer = t.editor.clone();
        let revision = t.revision;
        let contents = buffer.update(cx, |state, _| state.nrr_savepoint());
        let savepoint = t.savepoint.snapshot(revision, contents);
        let snapshot = buffer.read(cx).text().clone();
        let existing = t.file.clone().filter(|_| mode == SaveMode::Save);
        let simple_backup = self.settings.prefs.simple_backup;
        let backup_root = self.settings.extra.backups.clone();
        let backup = self.settings.prefs.backup_on_save
            && existing.as_ref().is_some_and(|s| !s.stamp().is_empty());
        let store = self.recovery.store.clone();
        let history_snapshot = t.history.borrow().generation();
        let dialog = existing.is_none().then(|| {
            let name = mode.suggestion(&t.title);
            cx.prompt_for_new_path(
                &self
                    .settings
                    .extra
                    .folder(t.file.as_ref().map(Source::path))
                    .unwrap_or_else(|| t.output_folder()),
                Some(&name),
            )
        });
        t.saving = true;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let destination = match dialog {
                Some(dialog) => Some(dialog.await),
                None => None,
            };
            let result = cx
                .background_spawn(async move {
                    let target = match destination {
                        Some(Ok(Ok(Some(path)))) => Some(Source::new_utf8(&path)),
                        Some(Ok(Ok(None))) => None,
                        Some(_) => Some(Err("Save dialog unavailable".to_owned())),
                        None => existing.map(Ok),
                    };
                    target.map(|file| {
                        file.and_then(|source| {
                            let write =
                                |source| mode.write(source, &snapshot, classic_mac, &encoding);
                            if backup {
                                store
                                    .as_ref()
                                    .ok_or("Backup folder unavailable")?
                                    .with_backup_in(
                                        backup_root.as_deref(),
                                        source,
                                        simple_backup,
                                        write,
                                    )
                            } else {
                                write(source)
                            }
                        })
                    })
                })
                .await;
            let _ = view.update_in(cx, |p, w, cx| {
                let Some(i) = p.tabs.iter().position(|t| t.editor == buffer) else {
                    return;
                };
                let tab = &mut p.tabs[i];
                tab.saving = false;
                match result {
                    Some(Ok(SaveResult::Copy(path))) => {
                        p.remember_directory(&path, cx);
                        p.status = format!("Copy saved to {}", path.display());
                    }
                    Some(Ok(SaveResult::Document(source))) => {
                        let contents = buffer.read(cx).nrr_content_state();
                        tab.savepoint.saved(savepoint, tab.revision, contents);
                        tab.history.borrow_mut().saved_through(history_snapshot);
                        w.refresh();
                        tab.external = None;
                        tab.output_encoding = None;
                        tab.title = source
                            .path()
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();

                        let recent = Recent::from(&source);
                        tab.file = Some(source);
                        tab.refresh_language(&p.definitions, p.settings.prefs, false, cx);
                        p.remember(recent, cx);
                        p.frame.dirty = true;
                        if i == p.active {
                            let tab = &p.tabs[i];
                            w.set_window_title(&format!("{} — {}", tab.title, PRODUCT.trim()));
                            w.set_document_path(tab.file.as_ref().map(Source::path));
                        }
                        p.write_later(true, cx);
                        if let Some(batch) = batch {
                            if p.tabs[i].revision != revision || p.tabs[i].reading {
                                p.status =
                                    "Stopped because the document changed during save".into();
                            } else {
                                if batch.close {
                                    p.remove(i, w, cx);
                                }
                                p.run_batch(batch, w, cx);
                            }
                        }
                    }
                    Some(Err(e)) => {
                        let message = format!("Could not save {}", tab.title);
                        let _reply =
                            w.prompt(PromptLevel::Warning, &message, Some(&e), &["OK"], cx);
                    }
                    None => p.status = "Save cancelled".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.stop_recording();
        let keep = self.panes.remove(self.tabs[index].editor.entity_id());
        if let Some(file) = self.tabs.remove(index).file {
            self.workspace.closed.push(Recent::from(&file));
            if self.workspace.closed.len() > 32 {
                self.workspace.closed.remove(0);
            }
        }
        let index = keep
            .and_then(|id| self.tabs.iter().position(|t| t.editor.entity_id() == id))
            .unwrap_or(index);
        if self.tabs.is_empty() {
            self.show_welcome(w, cx);
        } else {
            self.select(index.min(self.tabs.len() - 1), w, cx)
        }
        self.write_later(true, cx);
    }

    fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.review.is_none() && self.close_clone(w, cx) {
            return;
        }
        self.close_then(windows::Batch::closing(), w, cx);
    }

    fn close_then(&mut self, batch: windows::Batch, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.review.is_some() {
            return self.exit_review(w, cx);
        }
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        if t.saving || t.reading {
            return;
        }
        if !t.dirty() {
            self.remove(self.active, w, cx);
            return;
        }
        let id = t.editor.clone();
        let revision = t.revision;
        let tr = i18n::labels(self.settings.prefs.turkish);
        let dialog = w.prompt(
            PromptLevel::Warning,
            tr("Save changes before closing?"),
            Some(&t.title),
            &[tr("Save"), tr("Cancel"), tr("Discard")],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(choice @ (0 | 2)) = dialog.await {
                let _ = view.update_in(cx, |p, w, cx| {
                    if let Some(i) = p.tabs.iter().position(|t| {
                        t.editor == id && t.revision == revision && !t.saving && !t.reading
                    }) {
                        if choice == 0 {
                            p.select(i, w, cx);
                            p.save_then(i, SaveMode::Save, Some(batch), w, cx);
                        } else {
                            p.remove(i, w, cx);
                            p.run_batch(batch, w, cx);
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn confirm_quit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let peers = self.peers(cx);
        if self.busy() || peers.iter().any(|peer| peer.read(cx).busy()) {
            self.status = "Wait for saving to finish".into();
            cx.notify();
            return false;
        }
        if self.loading() || peers.iter().any(|peer| peer.read(cx).loading()) {
            self.status = "Wait for session restore to finish".into();
            cx.notify();
            return false;
        }
        if self.flush(cx) || (!self.unsaved() && peers.iter().all(|p| !p.read(cx).unsaved())) {
            return true;
        }
        let Some(snapshot) = self.quit_snapshot(cx) else {
            return false;
        };
        let tr = i18n::labels(self.settings.prefs.turkish);
        let dialog = w.prompt(
            PromptLevel::Warning,
            tr("Discard unsaved changes and quit?"),
            Some(tr(
                "Recovery is off or unavailable. Save your changes before quitting.",
            )),
            &[tr("Cancel"), tr("Discard and Quit")],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if let Ok(1) = dialog.await {
                let approved = view.update(cx, |pad, cx| {
                    if snapshot.permits(pad.quit_snapshot(cx)) {
                        return true;
                    }
                    let tr = i18n::labels(pad.settings.prefs.turkish);
                    pad.status =
                        tr("Quit cancelled. Review changes in all windows and try again.").into();
                    cx.notify();
                    false
                });
                if matches!(approved, Ok(true)) {
                    cx.update(|cx| cx.quit());
                }
            }
        })
        .detach();
        false
    }
}

impl Render for Pad {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "diagnostics")]
        probe::rendered();
        self.refresh_page_line(cx);
        self.sync_clone(cx);
        self.refresh_smart(cx);
        self.prepare_views(cx);
        self.end_empty_post_it(w);
        let post_it = self.views.options.post_it;
        let focus_mode = (self.views.options.focus || post_it) && !self.tabs.is_empty();
        self.update_menus(w, cx);
        let colors = chrome::Colors::current(cx);
        let chrome::Colors {
            bg,
            ink,
            line,
            soft,
            muted,
        } = colors;
        self.track_switcher(w);
        let show_tabs = !focus_mode
            && (!self.panes.split() || self.panes.review.is_some())
            && !self.settings.prefs.hide_tabs
            && (!self.settings.prefs.hide_single || self.tabs.len() > 1);
        let root = div()
            .on_modifiers_changed(cx.listener(Self::switcher_modifiers))
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(12.))
            .bg(rgb(bg))
            .text_color(rgb(ink))
            .on_action(cx.listener(|p, _: &ToggleFolders, _, cx| p.toggle_folders(cx)))
            .on_action(cx.listener(|p, _: &OpenFolder, w, cx| p.choose_folders(w, cx)))
            .on_action(
                cx.listener(|p, _: &ShowStyles, w, cx| {
                    p.open_settings(settings::Page::Style, w, cx)
                }),
            )
            .on_action(cx.listener(|p, slot: &shortcuts::ActivateSlot, w, cx| {
                if let Some(i) = slot.index(p.tabs.len()) {
                    p.navigate_macro_tab(i, macros::Destination::Slot(slot.0 as u8), w, cx);
                }
            }))
            .on_action(
                cx.listener(|p, mode: &shortcuts::Transfer, w, cx| p.transfer_keys(*mode, w, cx)),
            )
            .on_action(cx.listener(|p, _: &ShowShortcuts, w, cx| {
                p.open_settings(settings::Page::Shortcuts, w, cx)
            }))
            .on_action(cx.listener(|p, _: &ChangeEngine, w, cx| {
                p.open_settings(settings::Page::Engine, w, cx)
            }))
            .on_action(cx.listener(|p, _: &CustomizeMenus, w, cx| {
                p.open_settings(settings::Page::Menus, w, cx)
            }))
            .on_action(cx.listener(|p, _: &ShowSettings, w, cx| p.toggle_settings(w, cx)))
            .on_action(cx.listener(|p, a: &tools::Generate, w, cx| p.generate(a, w, cx)))
            .on_action(cx.listener(|p, _: &tools::RunCommand, w, cx| p.run_dialog(None, w, cx)))
            .on_action(
                cx.listener(|p, a: &tools::SavedCommand, w, cx| p.run_dialog(Some(&a.0), w, cx)),
            )
            .on_action(cx.listener(|p, _: &LeftToRight, _, cx| p.set_direction(Some(false), cx)))
            .on_action(cx.listener(|p, _: &RightToLeft, _, cx| p.set_direction(Some(true), cx)))
            .on_action(cx.listener(|p, _: &AutoDirection, _, cx| p.set_direction(None, cx)))
            .on_action(cx.listener(|p, _: &LineCr, w, cx| p.convert_ending(Ending::Cr, w, cx)))
            .on_action(cx.listener(|p, _: &AboutNotepad, w, cx| p.show_about(w, cx)))
            .on_action(cx.listener(|p, _: &DebugInfo, w, cx| p.show_debug_info(w, cx)))
            .on_action(cx.listener(|p, _: &CheckUpdates, _, cx| p.check_updates(true, cx)))
            .on_action(cx.listener(|p, _: &ToggleRecovery, w, cx| p.toggle_recovery(w, cx)))
            .on_action(cx.listener(|p, _: &NewWindow, _, cx| p.new_window(None, cx)))
            .on_action(cx.listener(|p, _: &NewTab, w, cx| p.insert(None, String::new(), w, cx)))
            .on_action(cx.listener(|p, _: &InstallCli, w, cx| p.install_cli(w, cx)))
            .on_action(cx.listener(|p, _: &LoadSession, w, cx| p.choose_session(w, cx)))
            .on_action(cx.listener(|p, _: &RelinkSession, w, cx| p.pick_session(true, w, cx)))
            .on_action(cx.listener(|p, _: &SaveSession, w, cx| p.save_session(w, cx)))
            .on_action(cx.listener(|p, _: &ExportNppSession, w, cx| p.export_npp_session(w, cx)))
            .on_action(cx.listener(|p, _: &OpenLog, w, cx| p.choose_mode(OpenMode::Log, w, cx)))
            .on_action(cx.listener(|p, _: &Open, w, cx| p.choose("", w, cx)))
            .on_action(cx.listener(|p, _: &CloseTab, w, cx| {
                if p.library.visible() {
                    p.toggle_library(w, cx);
                } else if p.settings.visible
                    || p.column.is_some()
                    || p.manager.is_some()
                    || p.designer.is_some()
                    || p.tool.is_some()
                    || p.workspace.visible()
                {
                    p.close_tools(w, cx);
                } else if p.find.is_some() {
                    p.hide_find(w, cx);
                } else {
                    p.close(w, cx);
                }
            }))
            .when(self.panes.review.is_none(), |root| {
                root.on_action(cx.listener(|p, _: &RecentFiles, w, cx| p.recent_panel(w, cx)))
                    .on_action(cx.listener(|p, _: &ReopenClosed, w, cx| p.reopen(w, cx)))
                    .on_action(
                        cx.listener(|p, _: &OpenWestern, w, cx| p.choose("Windows-1252", w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &OpenTurkish, w, cx| p.choose("Windows-1254", w, cx)),
                    )
                    .on_action(cx.listener(|p, a: &OpenAs, w, cx| p.choose(a.0.label(), w, cx)))
            })
            .on_action(cx.listener(|p, _: &Quit, w, cx| {
                if p.confirm_quit(w, cx) {
                    cx.quit()
                }
            }))
            .on_action(cx.listener(|p, _: &AlwaysOnTop, w, cx| p.toggle_top(w, cx)))
            .when(!post_it, |s| s.child(self.title_row(colors, w, cx)))
            .when(post_it, |s| s.child(self.post_it_grip(colors, cx)))
            .children(self.update_banner(colors, cx))
            .when(
                !focus_mode && !self.tabs.is_empty() && self.settings.prefs.toolbar,
                |root| root.child(self.toolbar(colors, w, cx)),
            )
            .when(show_tabs && !self.vertical_tabs(), |s| {
                s.child(self.tab_strip(colors, cx))
            });
        if self.tabs.is_empty() {
            return root
                .track_focus(&self.welcome_focus)
                .capture_action(cx.listener(|p, _: &input::Escape, w, cx| p.close_tools(w, cx)))
                .map(|s| {
                    if self.loading() {
                        s.child(self.restoring(colors))
                    } else {
                        s.child(self.welcome(colors, w, cx))
                    }
                })
                .children(self.workspace_panel(soft, line, ink, cx))
                .children(self.settings_panel(colors, w, cx))
                .children(self.tools_panel(colors, cx))
                .into_any_element();
        }
        self.refresh_outline(cx);
        let current = &self.tabs[self.active];
        w.set_window_edited(current.dirty());
        let page = current.file.as_ref().and_then(Source::page);
        root.on_action(cx.listener(|p, _: &ToggleDocuments, _, cx| p.toggle_documents(cx)))
            .on_action(cx.listener(|p, _: &ToggleMap, w, cx| p.toggle_map(w, cx)))
            .on_action(cx.listener(|p, _: &ShowFunctionList, w, cx| p.toggle_outline(w, cx)))
            .on_action(cx.listener(|p, _: &CompleteWord, w, cx| p.complete(w, cx)))
            .on_action(cx.listener(|p, _: &SignatureHint, w, cx| p.signature_hint(w, cx)))
            .on_action(cx.listener(|p, _: &PreviousSignature, w, cx| p.cycle_signature(-1, w, cx)))
            .on_action(cx.listener(|p, _: &NextSignature, w, cx| p.cycle_signature(1, w, cx)))
            .on_action(cx.listener(|p, _: &panels::ToggleClipboardHistory, _, cx| {
                p.toggle_clipboard_history(cx)
            }))
            .on_action(cx.listener(|p, _: &panels::ToggleCharacterPanel, w, cx| {
                p.toggle_character_panel(w, cx)
            }))
            .capture_action(cx.listener(|p, _: &input::Copy, w, cx| {
                if p.tape.recording() {
                    p.record_clipboard(macros::ClipboardAction::Copy, w, cx)
                } else {
                    p.collect_editor_clipboard(false, w, cx)
                }
            }))
            .capture_action(cx.listener(|p, _: &input::Cut, w, cx| {
                if p.tape.recording() {
                    p.record_clipboard(macros::ClipboardAction::Cut, w, cx)
                } else {
                    p.collect_editor_clipboard(true, w, cx)
                }
            }))
            .capture_action(cx.listener(|p, _: &input::Paste, w, cx| {
                p.record_clipboard(macros::ClipboardAction::Paste, w, cx)
            }))
            .on_action(cx.listener(|p, _: &BeginSelect, w, cx| p.begin_end_select(false, w, cx)))
            .on_action(
                cx.listener(|p, _: &BeginColumnSelect, w, cx| p.begin_end_select(true, w, cx)),
            )
            .on_action(cx.listener(|p, _: &Redact, w, cx| p.redact(w, cx)))
            .on_action(cx.listener(|p, _: &Summary, w, cx| p.summary(w, cx)))
            .on_action(cx.listener(|p, _: &PostIt, w, cx| p.toggle_post_it(w, cx)))
            .on_action(cx.listener(|p, _: &HideLines, w, cx| p.hide_lines(w, cx)))
            .on_action(cx.listener(|p, _: &ShowAllLines, _, cx| p.show_all_lines(cx)))
            .on_action(cx.listener(|p, _: &views::FocusMode, _, cx| p.toggle_focus_mode(cx)))
            .on_action(cx.listener(|p, op: &views::Sync, _, cx| p.toggle_sync(*op, cx)))
            .on_action(cx.listener(|p, op: &views::Level, _, cx| p.fold_level(*op, cx)))
            .on_action(
                cx.listener(|p, a: &definitions::Import, w, cx| p.import_definition(*a, w, cx)),
            )
            .on_action(cx.listener(|p, _: &DefineLanguage, w, cx| p.design_language(w, cx)))
            .on_action(cx.listener(|p, _: &ToggleToolbar, w, cx| {
                p.change_settings(Change::Toolbar(!p.settings.prefs.toolbar), w, cx)
            }))
            .on_action(cx.listener(|p, _: &ToggleNumbers, w, cx| {
                p.change_settings(Change::Numbers(!p.settings.prefs.numbers), w, cx)
            }))
            .on_action(cx.listener(|p, a: &symbols::Toggle, w, cx| p.toggle_symbol(*a, w, cx)))
            .on_action(cx.listener(|p, _: &ToggleWhitespace, w, cx| {
                p.change_settings(Change::Whitespace(!p.settings.prefs.whitespace), w, cx)
            }))
            .on_action(cx.listener(|p, action: &syntax::SetLanguage, w, cx| {
                p.choose_language(&action.0, w, cx)
            }))
            .on_action(cx.listener(|p, _: &ShowWindows, w, cx| p.show_windows(w, cx)))
            .on_action(
                cx.listener(|p, group: &windows::CloseGroup, w, cx| p.close_group(*group, w, cx)),
            )
            .on_action(cx.listener(|p, action: &windows::Sort, _, cx| p.sort_tabs(*action, cx)))
            .on_action(
                cx.listener(|p, action: &windows::Activate, w, cx| p.activate(action.0, w, cx)),
            )
            .on_action(cx.listener(|p, _: &FirstTab, w, cx| p.select(0, w, cx)))
            .on_action(cx.listener(|p, _: &LastTab, w, cx| p.select(p.tabs.len() - 1, w, cx)))
            .on_action(cx.listener(|p, _: &MoveTabLeft, _, cx| {
                p.reorder(
                    p.tabs[p.active].editor.entity_id(),
                    p.active.saturating_sub(1),
                    cx,
                )
            }))
            .on_action(cx.listener(|p, _: &MoveTabRight, _, cx| {
                p.reorder(p.tabs[p.active].editor.entity_id(), p.active + 1, cx)
            }))
            .on_action(cx.listener(|p, _: &ZoomIn, w, cx| p.view_zoom(Some(1), w, cx)))
            .on_action(cx.listener(|p, _: &ZoomOut, w, cx| p.view_zoom(Some(-1), w, cx)))
            .on_action(cx.listener(|p, _: &ResetZoom, w, cx| p.view_zoom(None, w, cx)))
            .capture_any_mouse_down(cx.listener(|p, e: &MouseDownEvent, w, cx| {
                if p.panes.review.is_some()
                    || p.find_contains(e.position, w)
                    || p.tool.is_some()
                    || p.workspace.visible()
                    || p.library.visible()
                    || p.designer.is_some()
                    || p.picker.is_some()
                    || p.column.is_some()
                    || p.manager.is_some()
                    || p.settings.visible
                {
                    return;
                }
                if let Some(pair) = p.pane_indices()
                    && let Some(i) = pair
                        .into_iter()
                        .find(|&i| p.tabs[i].editor.read(cx).hit_test(e.position).is_some())
                    && i != p.active
                {
                    p.select(i, w, cx);
                }
                p.text_gesture(e, w, cx);
                p.gutter_click(e, w, cx)
            }))
            .on_action(cx.listener(|p, _: &CloneView, w, cx| p.clone_view(w, cx)))
            .on_action(cx.listener(|p, _: &MoveToOtherView, w, cx| p.move_to_other_view(w, cx)))
            .on_action(cx.listener(|p, _: &RotateViews, w, cx| p.rotate_views(w, cx)))
            .on_action(cx.listener(|p, _: &MoveNewWindow, _, cx| {
                p.new_window(Some(p.tabs[p.active].editor.entity_id()), cx)
            }))
            .on_action(cx.listener(|p, _: &MoveOtherWindow, w, cx| p.move_other(w, cx)))
            .on_action(cx.listener(|p, _: &SplitView, w, cx| p.split(w, cx)))
            .on_action(cx.listener(|p, _: &SwitchPane, w, cx| p.switch_macro_view(w, cx)))
            .on_action(cx.listener(|p, _: &CompareTabs, w, cx| p.compare(w, cx)))
            .on_action(cx.listener(|p, _: &RecordMacro, w, cx| p.record(w, cx)))
            .on_action(cx.listener(|p, _: &PlayMacro, w, cx| p.play(w, cx)))
            .on_action(cx.listener(Pad::run_saved_macro))
            .on_action(cx.listener(|p, _: &RepeatMacro, w, cx| p.repeat_panel(w, cx)))
            .on_action(cx.listener(|p, _: &SavedMacros, w, cx| p.toggle_library(w, cx)))
            .on_action(cx.listener(|p, _: &ClearMacro, _, cx| p.clear_macro(cx)))
            .when(self.panes.review.is_none(), |root| {
                root.on_action(cx.listener(|p, _: &ChooseLanguage, w, cx| p.toggle_language(w, cx)))
                    .on_action(
                        cx.listener(|p, _: &ToggleMonitoring, w, cx| p.toggle_monitor(w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &GoLine, w, cx| p.go_line(w, cx)))
                    .on_action(cx.listener(|p, _: &ReloadFile, w, cx| p.reload(w, cx)))
                    .on_action(cx.listener(|p, _: &LineDuplicate, w, cx| {
                        p.transform(transform::Op::Duplicate, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &LineDelete, w, cx| {
                        p.transform(transform::Op::Delete, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &LineUp, w, cx| p.transform(transform::Op::Up, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &LineDown, w, cx| {
                            p.transform(transform::Op::Down, w, cx)
                        }),
                    )
                    .on_action(
                        cx.listener(|p, _: &LineAsc, w, cx| p.transform(transform::Op::Asc, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &LineDesc, w, cx| {
                            p.transform(transform::Op::Desc, w, cx)
                        }),
                    )
                    .on_action(cx.listener(|p, _: &LineNumeric, w, cx| {
                        p.transform(transform::Op::Numeric, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &LineNumericDesc, w, cx| {
                        p.transform(transform::Op::NumericDesc, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, edit: &transform::Edit, w, cx| p.transform(edit.0, w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &LineUnique, w, cx| {
                        p.transform(transform::Op::Unique, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &LineNonblank, w, cx| {
                        p.transform(transform::Op::Nonblank, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &SearchInternet, _, cx| p.web_search(cx)))
                    .on_action(
                        cx.listener(|p, a: &external::Viewer, _, cx| p.launch_viewer(*a, cx)),
                    )
                    .on_action(cx.listener(|p, _: &LineUpper, w, cx| {
                        p.transform(transform::Op::Upper, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &LineLower, w, cx| {
                        p.transform(transform::Op::Lower, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &LineLf, w, cx| p.convert_ending(Ending::Lf, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &LineCrlf, w, cx| p.convert_ending(Ending::Crlf, w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &Encode0, _, cx| p.set_encoding("UTF-8", cx)))
                    .on_action(cx.listener(|p, _: &Encode1, _, cx| p.set_encoding("UTF-8 BOM", cx)))
                    .on_action(cx.listener(|p, _: &Encode2, _, cx| p.set_encoding("UTF-16 LE", cx)))
                    .on_action(cx.listener(|p, _: &Encode3, _, cx| p.set_encoding("UTF-16 BE", cx)))
                    .on_action(
                        cx.listener(|p, _: &Encode4, _, cx| p.set_encoding("Windows-1252", cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &Encode5, _, cx| p.set_encoding("Windows-1254", cx)),
                    )
                    .on_action(
                        cx.listener(|p, a: &ConvertTo, _, cx| p.set_encoding(a.0.label(), cx)),
                    )
                    .on_action(cx.listener(|p, a: &ReopenAs, w, cx| p.reload_as(Some(a.0), w, cx)))
                    .on_action(
                        cx.listener(|p, _: &ColumnCursors, w, cx| p.column_edit(false, w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &NumberColumn, w, cx| p.column_edit(true, w, cx)))
                    .on_action(cx.listener(|p, _: &ToggleMark, _, cx| p.bookmark(None, cx)))
                    .on_action(cx.listener(|p, _: &NextMark, w, cx| p.step_mark(false, w, cx)))
                    .on_action(cx.listener(|p, _: &PreviousMark, w, cx| p.step_mark(true, w, cx)))
                    .on_action(cx.listener(|p, _: &InvertMarks, _, cx| p.invert_marks(cx)))
                    .on_action(cx.listener(|p, _: &CopyMarked, w, cx| {
                        p.marked_lines(bookmarks::Operation::Copy, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &CutMarked, w, cx| {
                        p.marked_lines(bookmarks::Operation::Cut, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &PasteMarked, w, cx| {
                        p.marked_lines(bookmarks::Operation::Paste, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &RemoveMarked, w, cx| {
                        p.marked_lines(bookmarks::Operation::Remove, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &KeepMarked, w, cx| {
                        p.marked_lines(bookmarks::Operation::Keep, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &ClearChangeHistory, w, cx| {
                        p.tabs[p.active].history.borrow_mut().clear();
                        p.status = "Change history cleared".into();
                        w.refresh();
                        cx.notify();
                    }))
                    .on_action(cx.listener(|p, _: &ClearMarks, _, cx| {
                        p.tabs[p.active].marks.clear(cx);
                        p.status = "Bookmarks cleared".into();
                        p.schedule(cx);
                        cx.notify();
                    }))
                    .capture_action(cx.listener(|p, _: &input::Search, w, cx| {
                        cx.stop_propagation();
                        p.show_find(find::TabKind::Find, w, cx)
                    }))
                    .capture_action(cx.listener(|p, _: &input::Replace, w, cx| {
                        cx.stop_propagation();
                        p.show_find(find::TabKind::Replace, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &AdvancedFind, w, cx| {
                        p.show_find(find::TabKind::Find, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &FindInProjects, w, cx| {
                        p.show_find(find::TabKind::Projects, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &ProjectOne, _, cx| p.show_project(0, cx)))
                    .on_action(cx.listener(|p, _: &ProjectTwo, _, cx| p.show_project(1, cx)))
                    .on_action(cx.listener(|p, _: &ProjectThree, _, cx| p.show_project(2, cx)))
                    .on_action(cx.listener(|p, _: &FindInFiles, w, cx| {
                        p.show_find(find::TabKind::Files, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &MarkDialog, w, cx| {
                        p.show_find(find::TabKind::Mark, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &FirstPage, w, cx| p.navigate(Direction::First, w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &PreviousPage, w, cx| {
                        p.navigate(Direction::Previous, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &NextPage, w, cx| p.navigate(Direction::Next, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &LastPage, w, cx| p.navigate(Direction::Last, w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &Save, w, cx| p.save(SaveMode::Save, w, cx)))
                    .on_action(cx.listener(|p, _: &SaveAs, w, cx| p.save(SaveMode::As, w, cx)))
                    .on_action(cx.listener(|p, _: &SaveCopy, w, cx| p.save(SaveMode::Copy, w, cx)))
                    .on_action(cx.listener(|p, _: &SaveAll, w, cx| p.save_all(w, cx)))
                    .on_action(cx.listener(|p, _: &RenameFile, w, cx| p.rename_file(w, cx)))
                    .on_action(cx.listener(|p, _: &MoveToTrash, w, cx| p.trash_file(w, cx)))
                    .on_action(cx.listener(|p, _: &ShortDate, w, cx| p.stamp(Stamp::Short, w, cx)))
                    .on_action(cx.listener(|p, _: &LongDate, w, cx| p.stamp(Stamp::Long, w, cx)))
                    .on_action(
                        cx.listener(|p, _: &CustomDate, w, cx| p.stamp(Stamp::Custom, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &CopyFilePath, _, cx| p.copy_paths(Paths::Current, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &CopyFileName, _, cx| p.copy_paths(Paths::Name, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &CopyDirectory, _, cx| {
                            p.copy_paths(Paths::Directory, cx)
                        }),
                    )
                    .on_action(
                        cx.listener(|p, _: &CopyAllNames, _, cx| p.copy_paths(Paths::Names, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &CopyAllPaths, _, cx| p.copy_paths(Paths::All, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &PasteHtml, w, cx| p.paste_format(Format::Html, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &PasteRtf, w, cx| p.paste_format(Format::Rtf, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &CopyBinary, w, cx| p.binary_copy(Binary::Copy, w, cx)),
                    )
                    .on_action(
                        cx.listener(|p, _: &CutBinary, w, cx| p.binary_copy(Binary::Cut, w, cx)),
                    )
                    .on_action(cx.listener(|p, _: &PasteBinary, w, cx| {
                        p.paste_format(Format::Binary, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &PasteBinaryHex, w, cx| {
                        p.paste_format(Format::Hex, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &CopyHexBinary, w, cx| {
                            p.binary_copy(Binary::Hex, w, cx)
                        }),
                    )
                    .on_action(cx.listener(|p, _: &ToggleReadOnly, _, cx| p.toggle_read_only(cx)))
                    .on_action(cx.listener(|p, _: &LockAllTabs, _, cx| p.all_read_only(true, cx)))
                    .on_action(
                        cx.listener(|p, _: &UnlockAllTabs, _, cx| p.all_read_only(false, cx)),
                    )
                    .on_action(cx.listener(|p, _: &SelectFindNext, w, cx| {
                        p.find_selection(false, true, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &SelectFindPrevious, w, cx| {
                        p.find_selection(true, true, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &VolatileNext, w, cx| {
                        p.find_selection(false, false, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &VolatilePrevious, w, cx| {
                        p.find_selection(true, false, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &EditLargeFile, w, cx| p.edit_large_file(w, cx)))
                    .on_action(cx.listener(|p, _: &ColumnEditor, w, cx| p.show_column(w, cx)))
                    .on_action(
                        cx.listener(|p, jump: &history::Jump, w, cx| p.history_jump(*jump, w, cx)),
                    )
                    .on_action(cx.listener(|p, a: &find::StyleAll, w, cx| p.style_all(*a, w, cx)))
                    .on_action(cx.listener(|p, a: &find::StyleOne, _, cx| p.style_one(*a, cx)))
                    .on_action(cx.listener(|p, a: &find::ClearStyle, _, cx| p.clear_style(*a, cx)))
                    .on_action(
                        cx.listener(|p, a: &find::JumpToStyle, w, cx| p.jump_to_style(*a, w, cx)),
                    )
                    .on_action(cx.listener(|p, a: &find::CopyStyle, _, cx| p.copy_style(*a, cx)))
                    .on_action(cx.listener(|p, _: &find::IncrementalSearch, w, cx| {
                        p.incremental_search(w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &find::CharacterRange, w, cx| p.character_range(w, cx)),
                    )
                    .on_action(cx.listener(|p, location: &file_actions::Location, _, cx| {
                        p.file_location(*location, cx)
                    }))
                    .on_action(cx.listener(|p, _: &PrintSettings, w, cx| {
                        p.open_settings(settings::Page::Print, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &PrintSelection, w, cx| {
                        p.output_document(Output::PrintSelection, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &ExportSelectionPdf, w, cx| {
                        p.output_document(Output::PdfSelection, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &PrintDocument, w, cx| {
                        p.output_document(Output::Print, w, cx)
                    }))
                    .on_action(
                        cx.listener(|p, _: &ExportPdf, w, cx| {
                            p.output_document(Output::Pdf, w, cx)
                        }),
                    )
                    .on_action(cx.listener(|p, _: &PrintNow, w, cx| {
                        p.output_document(Output::Immediate, w, cx)
                    }))
                    .on_action(cx.listener(|p, _: &Fold, _, cx| {
                        p.tabs[p.active].editor.update(cx, |e, cx| e.fold_all(cx))
                    }))
                    .on_action(cx.listener(|p, _: &Unfold, _, cx| {
                        p.tabs[p.active].editor.update(cx, |e, cx| e.unfold_all(cx))
                    }))
                    .on_action(cx.listener(|p, _: &Wrap, w, cx| p.toggle_wrap(w, cx)))
            })
            .capture_action(cx.listener(|p, _: &input::Escape, w, cx| {
                if p.cancel_playback(cx) || p.cancel_project_name(w, cx) {
                    cx.stop_propagation();
                } else if p.panes.comparing() {
                    p.exit_review(w, cx);
                    cx.stop_propagation();
                } else if p.column.is_some()
                    || p.manager.is_some()
                    || p.settings.visible
                    || p.designer.is_some()
                    || p.picker.is_some()
                    || p.tool.is_some()
                    || p.workspace.visible()
                {
                    p.close_tools(w, cx);
                    cx.stop_propagation();
                } else if p.library.visible() {
                    p.toggle_library(w, cx);
                    cx.stop_propagation();
                } else if p.find.is_some() {
                    p.hide_find(w, cx);
                    cx.stop_propagation();
                } else if p.views.options.post_it {
                    p.toggle_post_it(w, cx);
                    cx.stop_propagation();
                } else if p.views.options.focus {
                    p.toggle_focus_mode(cx);
                    cx.stop_propagation();
                } else if p.results.visible {
                    p.toggle_results(w, cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|p, _: &ToggleResults, w, cx| p.toggle_results(w, cx)))
            .on_action(cx.listener(|p, _: &FindInResults, w, cx| p.find_in_results(w, cx)))
            .on_action(cx.listener(|p, _: &NextResult, w, cx| p.next_result(false, w, cx)))
            .on_action(cx.listener(|p, _: &PreviousResult, w, cx| p.next_result(true, w, cx)))
            .on_action(cx.listener(|p, _: &NextTab, w, cx| p.switch_tab(false, w, cx)))
            .on_action(cx.listener(|p, _: &PreviousTab, w, cx| p.switch_tab(true, w, cx)))
            .children(self.language_panel(soft, line, ink, cx))
            .children(self.external_banner(soft, line, cx))
            .children(self.monitor_bar(colors, cx))
            .children(page.filter(|_| !current.following()).map(|page| {
                let file = current.file.as_ref().expect("page has a source");
                let tr = i18n::labels(self.settings.prefs.turkish);
                let previous = file.can_go_back();
                let next = file.can_go_forward();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .h(px(30.))
                    .bg(rgb(soft))
                    .border_b_1()
                    .border_color(rgb(line))
                    .child(
                        div()
                            .id("page-position")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .role(Role::Button)
                            .aria_label(tr("Go to page"))
                            .cursor_pointer()
                            .hover(move |s| s.underline())
                            .on_click(cx.listener(|p, _, w, cx| p.go_page(w, cx)))
                            .child(if current.monitor.as_ref().is_some_and(|m| m.at_tail()) {
                                format!(
                                    "{}   ·   {}   ·   {} {}",
                                    tr("Read only"),
                                    tr("Tail"),
                                    page.count,
                                    tr("pages")
                                )
                            } else {
                                format!(
                                    "{}   ·   {} {} / {}   ·   {:.2} MiB",
                                    if file.pending_ranges() > 0 {
                                        format!(
                                            "{} · {} {}",
                                            tr("Editing range"),
                                            file.pending_ranges(),
                                            tr("other unsaved ranges")
                                        )
                                    } else if file.editing_window() {
                                        tr("Editing range").to_string()
                                    } else {
                                        tr("Read only").to_string()
                                    },
                                    tr("Page"),
                                    if page.extra_pages != 0 {
                                        format!(
                                            "{}–{}",
                                            page.index + 1,
                                            page.index + 1 + page.extra_pages
                                        )
                                    } else {
                                        (page.index + 1).to_string()
                                    },
                                    page.count,
                                    page.size as f64 / 1048576.0
                                )
                            }),
                    )
                    .when(
                        current.monitor.is_none()
                            && current.file.as_ref().is_some_and(Source::read_only_page)
                            && !current.reading,
                        |row| {
                            row.child(
                                div()
                                    .id("edit-large-file")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .role(Role::Button)
                                    .aria_label(tr("Edit large file"))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(line)))
                                    .child(if page.size > rspad::document::LARGE_EDIT_LIMIT {
                                        tr("Edit range")
                                    } else {
                                        tr("Edit")
                                    })
                                    .on_click(cx.listener(|p, _, w, cx| p.edit_large_file(w, cx))),
                            )
                        },
                    )
                    .child(
                        div().flex().items_center().gap_1().children(
                            [
                                ("First", Direction::First, previous),
                                ("Previous", Direction::Previous, previous),
                                ("Next", Direction::Next, next),
                                ("Last", Direction::Last, next),
                            ]
                            .into_iter()
                            .map(|(label, dir, enabled)| {
                                let button = div()
                                    .id(label)
                                    .aria_label(tr(label))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .child(tr(label));
                                if enabled && !current.reading {
                                    button.cursor_pointer().hover(|s| s.bg(rgb(line))).on_click(
                                        cx.listener(move |p, _, w, cx| p.navigate(dir, w, cx)),
                                    )
                                } else {
                                    button.text_color(rgb(muted))
                                }
                            }),
                        ),
                    )
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(!focus_mode, |s| {
                        s.children(self.document_list(colors, w, cx))
                            .children(self.folder_panel(colors, w, cx))
                            .children(self.project_panel(colors, w, cx))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .when(show_tabs && self.vertical_tabs(), |s| {
                                s.flex_row().child(self.tab_strip(colors, cx))
                            })
                            .child(self.content(line, soft, muted, cx)),
                    )
                    .when(!focus_mode, |s| {
                        s.children(self.outline_panel(colors, w, cx))
                            .children(self.map_panel(colors, w, cx))
                            .children(self.utility_panel(colors, w, cx))
                    }),
            )
            .when(!focus_mode, |s| {
                s.children(self.find_results(colors, w, cx))
            })
            .when(
                (!focus_mode && self.settings.prefs.status_bar)
                    || self.recovery.warning.is_some()
                    || (!focus_mode && !self.status.is_empty()),
                |s| s.child(self.status_bar(colors, w, cx)),
            )
            .children(self.find_panel(colors, w, cx))
            .children(self.workspace_panel(soft, line, ink, cx))
            .children(self.library_panel(soft, line, ink, cx))
            .children(self.settings_panel(colors, w, cx))
            .children(self.windows_panel(colors, cx))
            .children(self.designer_panel(colors, cx))
            .children(self.column_dialog(w, cx))
            .children(self.tools_panel(colors, cx))
            .children(self.switcher_panel(colors, w, cx))
            .into_any_element()
    }
}
