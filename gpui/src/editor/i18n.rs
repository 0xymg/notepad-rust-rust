//! Translate presentation strings only. Stable action names, keyboard bindings,
//! filenames and user-defined languages are independent of the UI language.
use super::*;
use std::collections::HashMap;
use std::sync::OnceLock;

const TURKISH: &str = include_str!("tr.tsv");

fn lookup(key: &str) -> Option<&'static str> {
    static TABLE: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            TURKISH
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .collect()
        })
        .get(key)
        .copied()
}

// Menu labels have a static lifetime in GPUI. Intern only translated values,
// deduplicate replacements and bound their total lifetime storage.
#[derive(Default)]
struct Pack {
    table: HashMap<String, &'static str>,
    intern: std::collections::HashSet<&'static str>,
    bytes: usize,
    active: bool,
}
thread_local! { static PACK:std::cell::RefCell<Pack>=std::cell::RefCell::default(); }
const LIMIT: usize = 256 * 1024;
fn parse(raw: &str) -> Result<HashMap<&str, &str>, String> {
    let mut map = HashMap::new();
    if raw.len() > LIMIT {
        return Err("Language file exceeds 256 KiB".into());
    }
    for (i, line) in raw.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let err = || format!("Invalid language row · {}", i + 1);
        let (source, value) = line.split_once('\t').ok_or_else(err)?;
        if [source, value]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 1024 || s.chars().any(char::is_control))
            || source
                .split_once("  ")
                .is_some_and(|(_, key)| !value.ends_with(key))
            || map.insert(source, value).is_some()
        {
            return Err(err());
        }
    }
    if map.is_empty() {
        return Err("No translations found".into());
    }
    Ok(map)
}
fn prepare(raw: &str) -> Result<HashMap<String, &'static str>, String> {
    let map = parse(raw)?;
    PACK.with_borrow_mut(|p| {
        let extra = map
            .values()
            .filter(|v| !p.intern.contains(**v))
            .map(|v| v.len())
            .sum::<usize>();
        if p.bytes + extra > 2 * 1024 * 1024 {
            return Err("Restart before importing more languages".into());
        }
        Ok(map
            .into_iter()
            .map(|(key, value)| {
                let value = if let Some(&v) = p.intern.get(value) {
                    v
                } else {
                    let v: &'static str = Box::leak(value.to_owned().into_boxed_str());
                    p.bytes += v.len();
                    p.intern.insert(v);
                    v
                };
                (key.to_owned(), value)
            })
            .collect())
    })
}
pub(super) fn install(raw: &str) -> Result<(), String> {
    let table = if raw.is_empty() {
        HashMap::new()
    } else {
        prepare(raw)?
    };
    PACK.with_borrow_mut(|p| p.table = table);
    Ok(())
}
pub(super) fn activate(on: bool) {
    PACK.with_borrow_mut(|p| p.active = on)
}
pub(super) fn available() -> bool {
    PACK.with_borrow(|p| !p.table.is_empty())
}
fn custom(key: &str) -> Option<&'static str> {
    PACK.with_borrow(|p| {
        if p.active {
            p.table.get(key).copied()
        } else {
            None
        }
    })
}
#[cfg(not(target_os = "linux"))]
fn translated(key: &str, turkish: bool) -> Option<&'static str> {
    if turkish { lookup(key) } else { custom(key) }
}
#[cfg(target_os = "linux")]
fn translated(key: &str, turkish: bool) -> Option<&'static str> {
    let value = if turkish { lookup(key) } else { custom(key) };
    linux::text::adapted(key, value, turkish)
}
pub(super) fn labels(turkish: bool) -> fn(&'static str) -> &'static str {
    if turkish {
        |key| translated(key, true).unwrap_or(key)
    } else {
        |key| translated(key, false).unwrap_or(key)
    }
}

fn localize(menu: &mut Menu, turkish: bool) {
    if let Some(title) = translated(&menu.name, turkish) {
        menu.name = title.into()
    }
    for item in &mut menu.items {
        match item {
            MenuItem::Submenu(sub) => localize(sub, turkish),
            MenuItem::Action { name, action, .. }
                if action
                    .as_any()
                    .downcast_ref::<syntax::SetLanguage>()
                    .is_none_or(|id| {
                        matches!(id.0.as_ref(), languages::AUTO | languages::PLAIN)
                    })
                    && !action.as_any().is::<tools::SavedCommand>()
                    && !action.as_any().is::<library::RunSaved>()
                    && !action.as_any().is::<windows::Activate>() =>
            {
                if let Some(title) = translated(name, turkish) {
                    *name = title.into()
                }
            }
            _ => {}
        }
    }
}

pub(super) fn menus(mut items: Vec<Menu>, turkish: bool) -> Vec<Menu> {
    if turkish || cfg!(target_os = "linux") || PACK.with_borrow(|p| p.active) {
        items.iter_mut().for_each(|m| localize(m, turkish));
    }
    items
}
pub(super) fn display(label: SharedString, turkish: bool) -> SharedString {
    translated(&label, turkish).map_or(label, Into::into)
}
pub(super) fn message(label: &str, turkish: bool) -> String {
    if let Some(v) = translated(label, turkish) {
        return v.to_owned();
    }
    // Only interpolate numeric limits from our own prompts. Never translate
    // a user-provided path, search term or the tail of a diagnostic.
    for template in [
        "Enter a page from 1 to {}",
        "Enter a byte offset from 0 to {}",
        "Enter a line from 1 to {}",
        "Looking for line {}…",
        "Restored {} unsaved tab(s)",
        "Could not reopen {} file(s)",
        "Loaded {} session files",
        "Macro completed · {} run",
        "Macro completed · {} runs",
    ] {
        if let Some((before, after)) = template.split_once("{}")
            && let Some(n) = label
                .strip_prefix(before)
                .and_then(|v| v.strip_suffix(after))
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
            && let Some(local) = translated(template, turkish)
            && local.matches("{}").count() == 1
        {
            return local.replacen("{}", n, 1);
        }
    }
    if let Some((prefix, detail)) = label.split_once(" · ")
        && let Some(v) = translated(prefix, turkish)
    {
        return format!("{v} · {detail}");
    }
    label.to_string()
}

impl Pad {
    pub(super) fn import_ui_pack(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.recovery.store.clone() else {
            return;
        };
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(labels(self.settings.prefs.turkish)("Import language TSV…").into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Ok(Some(paths))) = dialog.await else {
                return;
            };
            let Some(path) = paths.first().cloned() else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    use std::io::Read;
                    use std::os::unix::fs::OpenOptionsExt;
                    let file = std::fs::File::options()
                        .read(true)
                        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                        .open(path)
                        .map_err(|e| e.to_string())?;
                    if !file.metadata().is_ok_and(|m| m.is_file()) {
                        return Err("Choose a regular file".to_owned());
                    }
                    let mut raw = String::new();
                    file.take(LIMIT as u64 + 1)
                        .read_to_string(&mut raw)
                        .map_err(|e| e.to_string())?;
                    parse(&raw)?;
                    Ok(raw)
                })
                .await;
            let _ = view.update_in(cx, |p, w, cx| {
                let result = result.and_then(|raw| {
                    let table = prepare(&raw)?;
                    store.save_ui_pack(&raw).map_err(|e| e.to_string())?;
                    PACK.with_borrow_mut(|p| p.table = table);
                    Ok(())
                });
                match result {
                    Ok(()) => {
                        p.frame.dirty = true;
                        for other in p.peers(cx) {
                            other.update(cx, |pad, cx| {
                                pad.frame.dirty = true;
                                cx.notify()
                            })
                        }
                        p.change_settings(settings::Change::CustomUi, w, cx);
                        p.settings.feedback = "Language file imported".into();
                        cx.refresh_windows();
                    }
                    Err(e) => p.settings.feedback = e,
                }
                cx.notify()
            });
        })
        .detach()
    }
}

#[cfg(test)]
mod tests {
    use super::{Menu, MenuItem, TURKISH, labels, lookup, menus};
    use crate::editor::{NewTab, ViewChecks, document_menus, languages, syntax};
    use std::collections::HashSet;

    #[test]
    fn dialog_and_status_translations_preserve_user_values() {
        for label in [
            "You are here:",
            "Close dialog",
            "Edit large file",
            "Sort Tabs",
            "Enter a valid UTF-8 byte offset outside a CRLF pair",
            "No matching language",
            "Save cancelled",
            "The active document is read-only",
            "Macro name",
        ] {
            assert_ne!(super::message(label, true), label, "{label}");
        }
        assert_eq!(
            super::message("Moved to Trash · new edits kept in this tab", true),
            "Çöp Sepeti’ne taşındı · yeni düzenlemeler bu sekmede korundu"
        );
        assert_eq!(
            super::message("Moved to Trash · /tmp/Open · Windows.txt", true),
            "Çöp Sepeti’ne taşındı · /tmp/Open · Windows.txt"
        );
        assert_eq!(
            super::message("Enter a page from 1 to 54321", true),
            "1 ile 54321 arasında bir sayfa girin"
        );
        assert_eq!(
            super::message("Enter a page from 1 to notes.txt", true),
            "Enter a page from 1 to notes.txt"
        );
    }
    #[test]
    fn recovery_and_macro_messages_localize_only_known_fields() {
        for (en, tr) in [
            ("Checkpoint pending…", "Kurtarma kaydı bekliyor…"),
            (
                "Restored 2 unsaved tab(s)",
                "Kaydedilmemiş 2 sekme geri yüklendi",
            ),
            ("Could not reopen 3 file(s)", "3 dosya yeniden açılamadı"),
            (
                "Recovery failed · /tmp/Save.txt",
                "Kurtarma kaydı başarısız · /tmp/Save.txt",
            ),
            ("Macro completed · 1 run", "Makro 1 kez çalıştı"),
            ("Macro completed · 12 runs", "Makro 12 kez çalıştı"),
            ("Restored abc unsaved tab(s)", "Restored abc unsaved tab(s)"),
        ] {
            assert_eq!(super::message(en, true), tr);
            assert_eq!(super::message(en, false), en);
        }
        assert_eq!(syntax::label("text", true).as_ref(), "Düz Metin");
        assert_eq!(syntax::label("udl:Plain Text", true).as_ref(), "Plain Text");
    }

    #[test]
    fn numeric_prompts_keep_the_limit_in_an_imported_language() {
        super::install(
            "Enter a page from 1 to {}\tSeite von 1 bis {}\nEnter a line from 1 to {}\tZeile",
        )
        .unwrap();
        super::activate(true);
        assert_eq!(
            super::message("Enter a page from 1 to 25", false),
            "Seite von 1 bis 25"
        );
        assert_eq!(
            super::message("Enter a line from 1 to 25", false),
            "Enter a line from 1 to 25"
        );
        assert_eq!(
            super::message("Enter a byte offset from 0 to 4096", false),
            "Enter a byte offset from 0 to 4096"
        );
        super::activate(false);
    }
    #[test]
    fn custom_pack_fallback_hotkeys_and_dynamic_names() {
        let raw = include_str!("../../../docs/examples/de.tsv");
        super::install(raw).unwrap();
        super::activate(true);
        assert_eq!(labels(false)("File"), "Datei");
        assert_eq!(labels(false)("Unknown"), "Unknown");
        let hotkey = if cfg!(target_os = "linux") {
            "Ctrl+F"
        } else {
            "⌘F"
        };
        assert_eq!(labels(false)("Find  ⌘F"), format!("Suchen  {hotkey}"));
        assert!(labels(false)("Search results").len() > 30);
        assert!(super::install("Find  ⌘F\tSuchen").is_err());
        assert!(super::install("File\tA\nFile\tB").is_err());
        let items = menus(
            vec![Menu::new("File").items([MenuItem::action(
                "Search",
                syntax::SetLanguage("Search".into()),
            )])],
            false,
        );
        assert!(matches!(&items[0].items[0],MenuItem::Action{name,..} if name.as_ref()=="Search"));
        super::activate(false);
        super::install("").unwrap();
        assert_eq!(labels(false)("File"), "File");
    }
    #[test]
    fn translations_preserve_hotkeys_and_user_text() {
        let mut keys = HashSet::new();
        for row in TURKISH.lines() {
            let (en, tr) = row.split_once('\t').unwrap();
            assert!(
                keys.insert(en) && !tr.trim().is_empty() && !tr.contains('\t'),
                "{en}"
            );
            if let Some((_, key)) = en.split_once("  ") {
                assert!(tr.ends_with(key), "{en}");
            }
            assert_eq!(lookup(en), Some(tr));
            // Linux has its own wording, `linux::text` tests it.
            #[cfg(not(target_os = "linux"))]
            {
                assert_eq!(labels(false)(en), en);
                assert_eq!(labels(true)(en), tr);
            }
        }
        let items = menus(
            vec![Menu::new("File").items([
                MenuItem::action("New Tab", NewTab).checked(true),
                MenuItem::action("Search", syntax::SetLanguage("custom".into())),
            ])],
            true,
        );
        assert_eq!(items[0].name.as_ref(), "Dosya");
        assert!(
            matches!(&items[0].items[0],MenuItem::Action{name,action,checked:true,..} if name.as_ref()=="Yeni Sekme" && action.as_any().is::<NewTab>())
        );
        assert!(matches!(&items[0].items[1],MenuItem::Action{name,..} if name.as_ref()=="Search"));
    }

    #[test]
    fn menu_and_encoding_actions_remain_reachable_in_turkish() {
        fn walk(m: &Menu, entries: &mut Vec<String>) {
            entries.push(m.name.to_string());
            for item in &m.items {
                match item {
                    MenuItem::Submenu(sub) => walk(sub, entries),
                    MenuItem::Action { name, .. } => entries.push(name.to_string()),
                    _ => {}
                }
            }
        }
        let mut names = vec![];
        for menu in menus(
            document_menus(
                languages::AUTO,
                &[],
                0,
                &[],
                ViewChecks::default(),
                &Default::default(),
                &Default::default(),
            ),
            true,
        ) {
            walk(&menu, &mut names);
        }
        for label in [
            "Dosya",
            "Düzen",
            "Bul",
            "Görünüm",
            "Sekmeyi Kapat",
            "Yazarken Ara",
            "ISO-8859-9",
            "ISO-8859-10",
            "KOI8-U",
            "İşaretli Satırları Pano İçeriğiyle Değiştir",
            "DOS-857",
            "Tercihler…",
            "Dil",
            "Düzeyi Katla",
            "Pano Geçmişi",
            "Yardım",
            "NotepadRR Hakkında",
            "Hata Ayıklama Bilgileri…",
            "Şimdi Yazdır",
            "Sağdan Sola Metin Yönü",
            "TIS-620",
            "GB2312",
            "Özet…",
            "Satırları Gizle",
            "Sembolleri Göster",
            "Satır Sonlarını Göster",
            "Arama Sonuçlarında Bul…",
            "Her Zaman Üstte",
            "Seçimi Başlat/Bitir",
            "Tüm Dosya Yollarını Kopyala",
            "Sonrakini Bul (Geçici)",
            "Tüm Belgeleri Salt Okunur Yap",
            "HTML İçeriğini Yapıştır",
            "Tarih ve Saat (özel)",
            "Notepad++ Oturumu Dışa Aktar…",
        ] {
            assert!(names.iter().any(|name| name == label), "{label}");
        }
    }
}
