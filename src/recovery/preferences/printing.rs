use serde::{Deserialize, Serialize};

// The discriminants are shared with the Core Text renderer in DocumentActions.m.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintField {
    #[default]
    Blank = 0,
    Filename = 1,
    Path = 2,
    Date = 3,
    Time = 4,
    Page = 5,
    PageOf = 6,
    Count = 7,
    Custom = 8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintColor {
    #[default]
    BlackOnWhite,
    NoBackground,
    Wysiwyg,
    Invert,
}

impl PrintColor {
    pub fn foreground(self, rgb: u32) -> u32 {
        match self {
            Self::BlackOnWhite => 0,
            Self::Invert => rgb ^ 0xffffff,
            _ => rgb,
        }
    }
}

fn read_color<'de, D: serde::Deserializer<'de>>(d: D) -> Result<PrintColor, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Current(PrintColor),
        Legacy(bool),
    }
    Ok(match Stored::deserialize(d)? {
        Stored::Current(mode) => mode,
        Stored::Legacy(true) => PrintColor::NoBackground,
        Stored::Legacy(false) => PrintColor::BlackOnWhite,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintSettings {
    pub letter: bool,
    pub landscape: bool,
    pub line_numbers: bool,
    pub font_size: u8,
    pub font: u8,
    #[serde(alias = "syntax_colors", deserialize_with = "read_color")]
    pub color: PrintColor,
    pub form_feed: bool,
    /// Left, right, top and bottom in millimeters.
    pub margins: [u8; 4],
    /// Left, center, right in the header, then the same order in the footer.
    pub fields: [PrintField; 6],
}

impl Default for PrintSettings {
    fn default() -> Self {
        let mut fields = [PrintField::Blank; 6];
        fields[4] = PrintField::Page;
        Self {
            letter: false,
            landscape: false,
            line_numbers: false,
            font_size: 10,
            font: 0,
            color: PrintColor::BlackOnWhite,
            form_feed: false,
            margins: [15, 15, 17, 17],
            fields,
        }
    }
}
impl PrintSettings {
    pub(super) fn is_valid(&self) -> bool {
        self.font < 4
            && (6..=24).contains(&self.font_size)
            && self.margins.iter().all(|mm| (10..=50).contains(mm))
    }
    pub fn render_options(self, ink: u32, paper: u32) -> [u8; 21] {
        let mut out = [0; 21];
        out[..4].copy_from_slice(&[
            self.letter.into(),
            self.landscape.into(),
            self.line_numbers.into(),
            self.font_size,
        ]);
        out[4..8].copy_from_slice(&self.margins);
        out[8..14].copy_from_slice(&self.fields.map(|v| v as u8));
        out[14] = self.form_feed.into();
        let (ink, paper) = match self.color {
            PrintColor::BlackOnWhite | PrintColor::NoBackground => (0, 0xffffff),
            mode => (mode.foreground(ink), mode.foreground(paper)),
        };
        out[15..18].copy_from_slice(&ink.to_be_bytes()[1..]);
        out[18..].copy_from_slice(&paper.to_be_bytes()[1..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::Preferences;
    use super::*;
    #[test]
    fn print_palette_and_legacy_settings() {
        let old: Preferences =
            serde_json::from_str(r#"{"printing":{"syntax_colors":true}}"#).unwrap();
        assert_eq!(old.printing.color, PrintColor::NoBackground);
        assert!(!old.virtual_space && !old.printing.form_feed);
        assert_eq!(PrintColor::NoBackground.foreground(0x456789), 0x456789);
        assert_eq!(PrintColor::BlackOnWhite.foreground(0x456789), 0);
        let mut prefs = old;
        prefs.virtual_space = true;
        prefs.printing.color = PrintColor::Wysiwyg;
        assert_eq!(
            prefs.printing.render_options(0x102030, 0x405060)[15..],
            [16, 32, 48, 64, 80, 96]
        );
        prefs.printing.color = PrintColor::Invert;
        assert_eq!(
            prefs.printing.render_options(0x102030, 0x405060)[15..],
            [239, 223, 207, 191, 175, 159]
        );
        assert_eq!(
            serde_json::from_slice::<Preferences>(&serde_json::to_vec(&prefs).unwrap()).unwrap(),
            prefs
        );
    }

    #[test]
    fn old_profiles_keep_versioned_backups_and_page_number() {
        let old: Preferences = serde_json::from_str(r#"{"backup_on_save":true}"#).unwrap();
        assert!(old.backup_on_save && !old.simple_backup);
        assert_eq!(
            old.printing.render_options(0, 0xffffff),
            [
                0, 0, 0, 10, 15, 15, 17, 17, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 255, 255, 255
            ]
        );
        let mut prefs = old;
        prefs.simple_backup = true;
        prefs.printing = PrintSettings {
            letter: true,
            landscape: true,
            line_numbers: true,
            font_size: 18,
            font: 2,
            color: PrintColor::NoBackground,
            form_feed: true,
            margins: [10, 20, 30, 40],
            fields: [
                PrintField::Filename,
                PrintField::Date,
                PrintField::Time,
                PrintField::Path,
                PrintField::PageOf,
                PrintField::Count,
            ],
        };
        let read: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(read.validate().unwrap(), prefs);
        assert_eq!(
            read.printing.render_options(0, 0xffffff),
            [
                1, 1, 1, 18, 10, 20, 30, 40, 1, 3, 4, 2, 6, 7, 1, 0, 0, 0, 255, 255, 255
            ]
        );
        prefs.printing.margins[2] = 51;
        assert!(prefs.validate().is_err());
        prefs.printing.margins[2] = 25;
        prefs.printing.font_size = 0;
        assert!(prefs.validate().is_err());
    }
}
