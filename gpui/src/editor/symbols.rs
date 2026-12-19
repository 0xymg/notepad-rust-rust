//! View commands share a single preferences update across tabs, clones and windows.
use super::*;
use rspad::recovery::preferences::Preferences;

mod markers;
use markers::{ALL, CONTROLS, EOL, NON_PRINTING, WRAP};

#[derive(Action, Clone, Copy, PartialEq, Debug)]
#[action(namespace=rspad, no_json)]
pub(super) enum Toggle {
    Eol,
    NonPrinting,
    Controls,
    Wrap,
    All,
    Guides,
}

impl Toggle {
    fn flag(self) -> u8 {
        match self {
            Self::Eol => EOL,
            Self::NonPrinting => NON_PRINTING,
            Self::Controls => CONTROLS,
            Self::Wrap => WRAP,
            Self::All => ALL,
            Self::Guides => 0,
        }
    }

    pub(super) fn checked(self, prefs: Preferences) -> bool {
        match self {
            Self::Guides => prefs.indent_guides,
            Self::All => prefs.whitespace && prefs.symbols & ALL == ALL,
            _ => prefs.symbols & self.flag() != 0,
        }
    }

    pub(super) fn change(self, prefs: Preferences) -> Change {
        let enable = !self.checked(prefs);
        match self {
            Self::Guides => Change::Guides(enable),
            Self::All => Change::Symbols(
                if enable {
                    prefs.symbols | ALL
                } else {
                    prefs.symbols & !ALL
                },
                enable,
            ),
            _ => Change::Symbols(prefs.symbols ^ self.flag(), prefs.whitespace),
        }
    }
}

pub(super) fn menu(prefs: Preferences) -> MenuItem {
    let item = |name: &'static str, action: Toggle| {
        MenuItem::action(name, action).checked(action.checked(prefs))
    };
    MenuItem::submenu(Menu::new("Show Symbol").items([
        MenuItem::action("Show Space and Tab", ToggleWhitespace).checked(prefs.whitespace),
        item("Show End of Line", Toggle::Eol),
        item("Show Non-Printing Characters", Toggle::NonPrinting),
        item("Show Control Characters & Unicode EOL", Toggle::Controls),
        item("Show All Characters", Toggle::All),
        MenuItem::Separator,
        item("Show Indent Guide", Toggle::Guides),
        item("Show Wrap Symbol", Toggle::Wrap),
    ]))
}

impl Pad {
    pub(super) fn toggle_symbol(&mut self, action: Toggle, w: &mut Window, cx: &mut Context<Self>) {
        self.change_settings(action.change(self.settings.prefs), w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{ALL, Change, EOL, Preferences, Toggle, WRAP};
    #[test]
    fn show_all_toggles_characters_but_keeps_independent_guides_and_wrap() {
        let mut prefs = Preferences {
            symbols: WRAP | EOL,
            ..Default::default()
        };
        assert!(!Toggle::All.checked(prefs));
        assert!(Toggle::Wrap.checked(prefs));
        assert!(Toggle::Eol.checked(prefs));
        assert!(
            matches!(Toggle::All.change(prefs), Change::Symbols(mask,true) if mask == WRAP | ALL)
        );
        prefs.whitespace = true;
        prefs.symbols |= ALL;
        assert!(Toggle::All.checked(prefs));
        assert!(matches!(
            Toggle::All.change(prefs),
            Change::Symbols(WRAP, false)
        ));
        assert!(
            matches!(Toggle::Guides.change(prefs), Change::Guides(v) if v != prefs.indent_guides)
        );
        assert!(
            matches!(Toggle::Eol.change(prefs), Change::Symbols(mask,true) if mask == prefs.symbols & !EOL)
        );
    }
}
