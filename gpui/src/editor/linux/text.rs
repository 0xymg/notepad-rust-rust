//! The interface speaks of a Mac. Say what a Linux desktop calls the same.
use std::{cell::RefCell, collections::HashMap, sync::OnceLock};

const WORDING: &str = include_str!("text.tsv");

fn wording(key: &str, turkish: bool) -> Option<&'static str> {
    static TABLE: OnceLock<HashMap<&str, [&str; 2]>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            WORDING
                .lines()
                .skip(1)
                .filter_map(|line| {
                    let mut parts = line.split('\t');
                    Some((parts.next()?, [parts.next()?, parts.next()?]))
                })
                .collect()
        })
        .get(key)
        .map(|entry| entry[usize::from(turkish)])
}

// Some keys belong to the desktop there, see `super::keys`, or have another custom.
fn hotkey(symbols: &str) -> Option<String> {
    match symbols {
        "⌥⌘L" => return Some("Ctrl+Alt+Shift+L".into()),
        "⌥⌘D" => return Some("Ctrl+Alt+Shift+D".into()),
        "⌥⌘F" => return Some("Ctrl+H".into()),
        "⇧⌘Z" => return Some("Ctrl+Y".into()),
        _ => {}
    }
    let key = symbols.trim_start_matches(['⌃', '⌥', '⇧', '⌘']);
    let modifiers = &symbols[..symbols.len() - key.len()];
    if modifiers.is_empty() || key.is_empty() {
        return None;
    }
    let mut out = String::new();
    for (symbols, name) in [
        (['⌃', '⌘'], "Ctrl+"),
        (['⌥'; 2], "Alt+"),
        (['⇧'; 2], "Shift+"),
    ] {
        if modifiers.contains(symbols) {
            out.push_str(name);
        }
    }
    out.push_str(if key == "−" { "-" } else { key });
    Some(out)
}

/// The wording for a label, which `value` translates. None leaves it as it is.
pub fn adapted(key: &str, value: Option<&'static str>, turkish: bool) -> Option<&'static str> {
    let shown = value.unwrap_or(key);
    if let Some(text) = wording(key, turkish) {
        return Some(text);
    }
    let (label, symbols) = shown.rsplit_once("  ").unwrap_or(("", shown));
    let Some(keys) = hotkey(symbols) else {
        return value;
    };
    // The interface has a fixed number of labels, so this grows no further.
    thread_local! { static KNOWN: RefCell<HashMap<String, &'static str>> = RefCell::default(); }
    KNOWN.with_borrow_mut(|known| {
        if let Some(text) = known.get(shown) {
            return Some(*text);
        }
        let gap = if label.is_empty() { "" } else { "  " };
        let text: &'static str = format!("{label}{gap}{keys}").leak();
        known.insert(shown.to_owned(), text);
        Some(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapt(key: &'static str, value: &'static str, turkish: bool) -> &'static str {
        adapted(key, Some(value), turkish).unwrap()
    }

    #[test]
    fn hotkeys_are_written_out() {
        for (label, expected) in [
            ("Save  ⌘S", "Save  Ctrl+S"),
            ("Save all  ⌥⌘S", "Save all  Ctrl+Alt+S"),
            ("Redo  ⇧⌘Z", "Redo  Ctrl+Y"),
            ("Save as  ⇧⌘S", "Save as  Ctrl+Shift+S"),
            ("Zoom in  ⌘+", "Zoom in  Ctrl++"),
            ("Zoom out  ⌘−", "Zoom out  Ctrl+-"),
            ("Choose language  ⌥⌘L", "Choose language  Ctrl+Alt+Shift+L"),
            ("⇧⌘T", "Ctrl+Shift+T"),
            ("Two  words", "Two  words"),
        ] {
            let text = adapt(label, label, false);
            assert_eq!(text, expected);
            assert!(std::ptr::eq(text, adapt(label, label, false)));
        }
    }

    // The Classic Mac line ending is the only thing that keeps its name.
    #[test]
    fn no_label_mentions_a_mac() {
        // These belong to the parts of Settings that only exist there.
        let mac_only = ["Finder context menu", "Manage Finder Extensions…"];
        for line in include_str!("../tr.tsv").lines() {
            let (key, turkish) = line.split_once('\t').unwrap();
            if mac_only.contains(&key)
                || key.starts_with("To switch back, use Finder")
                || key.starts_with("Full screen · Option")
                || key.contains("Classic Mac")
                || key.starts_with("Macintosh")
            {
                continue;
            }
            for text in [adapt(key, key, false), adapt(key, turkish, true)] {
                assert!(
                    !text.contains(['⌘', '⌥', '⇧', '⌃'])
                        && ![
                            "Finder", " Mac ", "Mac.", "Mac'", "Mac’", "macOS", "Control-",
                            "Command,",
                        ]
                        .iter()
                        .any(|word| text.contains(word)),
                    "{text}"
                );
            }
        }
    }
}
