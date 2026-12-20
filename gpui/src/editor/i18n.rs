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

pub(super) fn labels(turkish: bool) -> fn(&'static str) -> &'static str {
    if turkish {
        |label| lookup(label).unwrap_or(label)
    } else {
        |label| label
    }
}

fn localize(menu: &mut Menu) {
    if let Some(title) = lookup(&menu.name) {
        menu.name = title.into();
    }
    for item in &mut menu.items {
        match item {
            MenuItem::Submenu(sub) => localize(sub),
            MenuItem::Action { name, action, .. }
                if !action.as_any().is::<syntax::SetLanguage>()
                    && !action.as_any().is::<tools::SavedCommand>()
                    && !action.as_any().is::<library::RunSaved>()
                    && !action.as_any().is::<windows::Activate>() =>
            {
                if let Some(title) = lookup(name) {
                    *name = title.into();
                }
            }
            _ => {}
        }
    }
}

pub(super) fn menus(mut items: Vec<Menu>, turkish: bool) -> Vec<Menu> {
    if turkish {
        items.iter_mut().for_each(localize);
    }
    items
}

pub(super) fn display(label: SharedString, turkish: bool) -> SharedString {
    if turkish && let Some(text) = lookup(&label) {
        return text.into();
    }
    label
}

#[cfg(test)]
mod tests {
    use super::{Menu, MenuItem, TURKISH, labels, menus};
    use crate::editor::{NewTab, ViewChecks, document_menus, languages, syntax};
    use std::collections::HashSet;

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
            assert_eq!(labels(false)(en), en);
            assert_eq!(labels(true)(en), tr);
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
