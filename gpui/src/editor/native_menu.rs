//! macOS has one application menu even when several editor windows are open.
use super::*;

struct InstalledBindings(KeymapVersion);
impl Global for InstalledBindings {}

// Compare the actual menu GPUI installed, not the last menu a particular
// window requested. In particular two identically labelled actions can
// point at different tabs, macros or languages.
fn matches_menu(menu: &Menu, installed: &OwnedMenu) -> bool {
    menu.name == installed.name
        && menu.disabled == installed.disabled
        && menu.items.len() == installed.items.len()
        && menu
            .items
            .iter()
            .zip(&installed.items)
            .all(|(item, old)| match (item, old) {
                (MenuItem::Separator, OwnedMenuItem::Separator) => true,
                (MenuItem::Submenu(a), OwnedMenuItem::Submenu(b)) => matches_menu(a, b),
                (MenuItem::SystemMenu(a), OwnedMenuItem::SystemMenu(b)) => {
                    a.name == b.name && a.menu_type == b.menu_type
                }
                (
                    MenuItem::Action {
                        name,
                        action,
                        os_action,
                        checked,
                        disabled,
                    },
                    OwnedMenuItem::Action {
                        name: n,
                        action: a,
                        os_action: os,
                        checked: c,
                        disabled: d,
                    },
                ) => {
                    name.as_ref() == n.as_str()
                        && checked == c
                        && disabled == d
                        && os_action == os
                        && action.partial_eq(a.as_ref())
                }
                _ => false,
            })
}

fn unchanged(items: &[Menu], old: &[OwnedMenu]) -> bool {
    items.len() == old.len() && items.iter().zip(old).all(|(a, b)| matches_menu(a, b))
}

pub(super) fn install(items: Vec<Menu>, cx: &mut App) {
    let version = cx.key_bindings().borrow().version();
    if cx
        .try_global::<InstalledBindings>()
        .is_some_and(|last| last.0 == version)
        && let Some(previous) = cx.get_menus()
        && unchanged(&items, &previous)
    {
        return;
    }
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    cx.set_menus(items);
    #[cfg(feature = "diagnostics")]
    probe::menu_installed(started.elapsed());
    cx.set_global(InstalledBindings(version));
}

#[cfg(test)]
mod tests {
    use super::{Menu, MenuItem, syntax, unchanged};
    fn sample(id: &'static str, checked: bool, disabled: bool) -> Menu {
        Menu::new("Language").items([
            MenuItem::Separator,
            MenuItem::submenu(
                Menu::new("R").items([MenuItem::action("Mode", syntax::SetLanguage(id.into()))
                    .checked(checked)
                    .disabled(disabled)]),
            ),
        ])
    }

    #[test]
    fn only_identical_nested_menus_can_reuse_the_installed_bar() {
        let old = [sample("rust", false, false).owned()];
        assert!(unchanged(&[sample("rust", false, false)], &old));
        assert!(!unchanged(&[sample("ruby", false, false)], &old));
        assert!(!unchanged(&[sample("rust", true, false)], &old));
        assert!(!unchanged(&[sample("rust", false, true)], &old));
        assert!(!unchanged(
            &[sample("rust", false, false).disabled(true)],
            &old
        ));
        assert!(!unchanged(&[], &old));
        let mut localized = sample("rust", false, false);
        localized.name = "Dil".into();
        assert!(!unchanged(&[localized], &old));
        let mut reordered = sample("rust", false, false);
        reordered.items.reverse();
        assert!(!unchanged(&[reordered], &old));
    }
}
