//! Stable document labels shared by file I/O, menus and persisted preferences.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    CentralEuropean,
    Cyrillic,
    Western,
    Greek,
    Turkish,
    Hebrew,
    Arabic,
    Baltic,
    Vietnamese,
    Thai,
    Koi8R,
    Latin9,
    MacRoman,
    ShiftJis,
    EucJp,
    EucKr,
    Big5,
    Gb18030,
}

impl Encoding {
    pub const ALL: &[Self] = &[
        Self::Utf8,
        Self::Utf8Bom,
        Self::Utf16Le,
        Self::Utf16Be,
        Self::CentralEuropean,
        Self::Cyrillic,
        Self::Western,
        Self::Greek,
        Self::Turkish,
        Self::Hebrew,
        Self::Arabic,
        Self::Baltic,
        Self::Vietnamese,
        Self::Thai,
        Self::Koi8R,
        Self::Latin9,
        Self::MacRoman,
        Self::ShiftJis,
        Self::EucJp,
        Self::EucKr,
        Self::Big5,
        Self::Gb18030,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::CentralEuropean => "Windows-1250",
            Self::Cyrillic => "Windows-1251",
            Self::Western => "Windows-1252",
            Self::Greek => "Windows-1253",
            Self::Turkish => "Windows-1254",
            Self::Hebrew => "Windows-1255",
            Self::Arabic => "Windows-1256",
            Self::Baltic => "Windows-1257",
            Self::Vietnamese => "Windows-1258",
            Self::Thai => "Windows-874",
            Self::Koi8R => "KOI8-R",
            Self::Latin9 => "ISO-8859-15",
            Self::MacRoman => "Macintosh",
            Self::ShiftJis => "Shift_JIS",
            Self::EucJp => "EUC-JP",
            Self::EucKr => "EUC-KR",
            Self::Big5 => "Big5",
            Self::Gb18030 => "GB18030",
        }
    }

    pub fn from_label(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|e| e.label() == name)
    }

    pub fn is_legacy(self) -> bool {
        !matches!(
            self,
            Self::Utf8 | Self::Utf8Bom | Self::Utf16Le | Self::Utf16Be
        )
    }

    pub(crate) fn legacy_codec(name: &str) -> Option<&'static encoding_rs::Encoding> {
        if !Self::from_label(name)?.is_legacy() {
            return None;
        }
        encoding_rs::Encoding::for_label(name.as_bytes())
    }
}
