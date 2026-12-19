//! Stable document labels shared by file I/O, menus and persisted preferences.
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::HashMap};

mod gb2312;
pub mod markup;
mod single_byte;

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
    Tis620,
    Koi8R,
    Koi8U,
    Iso8859_1,
    Iso8859_2,
    Iso8859_3,
    Iso8859_4,
    Iso8859_5,
    Iso8859_6,
    Iso8859_7,
    Iso8859_8,
    Iso8859_9,
    Iso8859_10,
    Iso8859_13,
    Iso8859_14,
    Latin9,
    Dos437,
    Dos720,
    Dos737,
    Dos775,
    Dos850,
    Dos852,
    Dos855,
    Dos857,
    Dos858,
    Dos860,
    Dos861,
    Dos862,
    Dos863,
    Dos865,
    Dos866,
    Dos869,
    MacRoman,
    ShiftJis,
    EucJp,
    EucKr,
    Big5,
    Gb2312,
    Gb18030,
}

/// Windows code pages shared by Notepad++ sessions and RTF headers.
pub const CODE_PAGES: &[(i32, Encoding)] = &[
    (65001, Encoding::Utf8),
    (1200, Encoding::Utf16Le),
    (1201, Encoding::Utf16Be),
    (1250, Encoding::CentralEuropean),
    (1251, Encoding::Cyrillic),
    (1252, Encoding::Western),
    (1253, Encoding::Greek),
    (1254, Encoding::Turkish),
    (1255, Encoding::Hebrew),
    (1256, Encoding::Arabic),
    (1257, Encoding::Baltic),
    (1258, Encoding::Vietnamese),
    (874, Encoding::Thai),
    (20866, Encoding::Koi8R),
    (21866, Encoding::Koi8U),
    (28591, Encoding::Iso8859_1),
    (28592, Encoding::Iso8859_2),
    (28593, Encoding::Iso8859_3),
    (28594, Encoding::Iso8859_4),
    (28595, Encoding::Iso8859_5),
    (28596, Encoding::Iso8859_6),
    (28597, Encoding::Iso8859_7),
    (28598, Encoding::Iso8859_8),
    (28599, Encoding::Iso8859_9),
    (28603, Encoding::Iso8859_13),
    (28604, Encoding::Iso8859_14),
    (437, Encoding::Dos437),
    (720, Encoding::Dos720),
    (737, Encoding::Dos737),
    (775, Encoding::Dos775),
    (850, Encoding::Dos850),
    (852, Encoding::Dos852),
    (855, Encoding::Dos855),
    (857, Encoding::Dos857),
    (858, Encoding::Dos858),
    (860, Encoding::Dos860),
    (861, Encoding::Dos861),
    (862, Encoding::Dos862),
    (863, Encoding::Dos863),
    (865, Encoding::Dos865),
    (866, Encoding::Dos866),
    (869, Encoding::Dos869),
    (28605, Encoding::Latin9),
    (10000, Encoding::MacRoman),
    (932, Encoding::ShiftJis),
    (51932, Encoding::EucJp),
    (51949, Encoding::EucKr),
    (950, Encoding::Big5),
    (54936, Encoding::Gb18030),
];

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
        Self::Tis620,
        Self::Koi8R,
        Self::Koi8U,
        Self::Iso8859_1,
        Self::Iso8859_2,
        Self::Iso8859_3,
        Self::Iso8859_4,
        Self::Iso8859_5,
        Self::Iso8859_6,
        Self::Iso8859_7,
        Self::Iso8859_8,
        Self::Iso8859_9,
        Self::Iso8859_10,
        Self::Iso8859_13,
        Self::Iso8859_14,
        Self::Latin9,
        Self::Dos437,
        Self::Dos720,
        Self::Dos737,
        Self::Dos775,
        Self::Dos850,
        Self::Dos852,
        Self::Dos855,
        Self::Dos857,
        Self::Dos858,
        Self::Dos860,
        Self::Dos861,
        Self::Dos862,
        Self::Dos863,
        Self::Dos865,
        Self::Dos866,
        Self::Dos869,
        Self::MacRoman,
        Self::ShiftJis,
        Self::EucJp,
        Self::EucKr,
        Self::Big5,
        Self::Gb2312,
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
            Self::Tis620 => "TIS-620",
            Self::Koi8R => "KOI8-R",
            Self::Koi8U => "KOI8-U",
            Self::Iso8859_1 => "ISO-8859-1",
            Self::Iso8859_2 => "ISO-8859-2",
            Self::Iso8859_3 => "ISO-8859-3",
            Self::Iso8859_4 => "ISO-8859-4",
            Self::Iso8859_5 => "ISO-8859-5",
            Self::Iso8859_6 => "ISO-8859-6",
            Self::Iso8859_7 => "ISO-8859-7",
            Self::Iso8859_8 => "ISO-8859-8",
            Self::Iso8859_9 => "ISO-8859-9",
            Self::Iso8859_10 => "ISO-8859-10",
            Self::Iso8859_13 => "ISO-8859-13",
            Self::Iso8859_14 => "ISO-8859-14",
            Self::Latin9 => "ISO-8859-15",
            Self::Dos437 => "DOS-437",
            Self::Dos720 => "DOS-720",
            Self::Dos737 => "DOS-737",
            Self::Dos775 => "DOS-775",
            Self::Dos850 => "DOS-850",
            Self::Dos852 => "DOS-852",
            Self::Dos855 => "DOS-855",
            Self::Dos857 => "DOS-857",
            Self::Dos858 => "DOS-858",
            Self::Dos860 => "DOS-860",
            Self::Dos861 => "DOS-861",
            Self::Dos862 => "DOS-862",
            Self::Dos863 => "DOS-863",
            Self::Dos865 => "DOS-865",
            Self::Dos866 => "DOS-866",
            Self::Dos869 => "DOS-869",
            Self::MacRoman => "Macintosh",
            Self::ShiftJis => "Shift_JIS",
            Self::EucJp => "EUC-JP",
            Self::EucKr => "EUC-KR",
            Self::Big5 => "Big5",
            Self::Gb2312 => "GB2312",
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

    pub(crate) fn legacy_codec(name: &str) -> Option<LegacyCodec> {
        let encoding = Self::from_label(name)?;
        if !encoding.is_legacy() {
            return None;
        }
        let table = match encoding {
            Self::Tis620 => &single_byte::TIS_620,
            Self::Gb2312 => return Some(LegacyCodec::Gb2312),
            Self::Iso8859_1 => &single_byte::ISO_8859_1,
            Self::Iso8859_2 => &single_byte::ISO_8859_2,
            Self::Iso8859_3 => &single_byte::ISO_8859_3,
            Self::Iso8859_4 => &single_byte::ISO_8859_4,
            Self::Iso8859_5 => &single_byte::ISO_8859_5,
            Self::Iso8859_6 => &single_byte::ISO_8859_6,
            Self::Iso8859_7 => &single_byte::ISO_8859_7,
            Self::Iso8859_8 => &single_byte::ISO_8859_8,
            Self::Iso8859_9 => &single_byte::ISO_8859_9,
            Self::Iso8859_13 => &single_byte::ISO_8859_13,
            Self::Iso8859_14 => &single_byte::ISO_8859_14,
            Self::Latin9 => &single_byte::ISO_8859_15,
            Self::Dos437 => &single_byte::DOS_437,
            Self::Dos720 => &single_byte::DOS_720,
            Self::Dos737 => &single_byte::DOS_737,
            Self::Dos775 => &single_byte::DOS_775,
            Self::Dos850 => &single_byte::DOS_850,
            Self::Dos852 => &single_byte::DOS_852,
            Self::Dos855 => &single_byte::DOS_855,
            Self::Dos857 => &single_byte::DOS_857,
            Self::Dos858 => &single_byte::DOS_858,
            Self::Dos860 => &single_byte::DOS_860,
            Self::Dos861 => &single_byte::DOS_861,
            Self::Dos862 => &single_byte::DOS_862,
            Self::Dos863 => &single_byte::DOS_863,
            Self::Dos865 => &single_byte::DOS_865,
            Self::Dos866 => &single_byte::DOS_866,
            Self::Dos869 => &single_byte::DOS_869,
            _ => return encoding_rs::Encoding::for_label(name.as_bytes()).map(LegacyCodec::Web),
        };
        Some(LegacyCodec::SingleByte(table))
    }
}

pub(crate) enum LegacyCodec {
    Gb2312,
    Web(&'static encoding_rs::Encoding),
    SingleByte(&'static [u16; 128]),
}

impl LegacyCodec {
    pub(crate) fn decode<'a>(&self, bytes: &'a [u8]) -> Option<Cow<'a, str>> {
        match self {
            Self::Gb2312 => gb2312::decode(bytes),
            Self::Web(codec) => codec.decode_without_bom_handling_and_without_replacement(bytes),
            Self::SingleByte(table) => {
                let mut text = String::with_capacity(bytes.len());
                for &byte in bytes {
                    if byte.is_ascii() {
                        text.push(char::from(byte));
                    } else {
                        let code = table[usize::from(byte - 0x80)];
                        if code == 0 {
                            return None;
                        }
                        text.push(char::from_u32(u32::from(code))?);
                    }
                }
                Some(Cow::Owned(text))
            }
        }
    }

    pub(crate) fn encode<'a>(&self, text: &'a str) -> Option<Cow<'a, [u8]>> {
        match self {
            Self::Gb2312 => gb2312::encode(text),
            Self::Web(codec) => {
                let (bytes, _, replaced) = codec.encode(text);
                (!replaced).then_some(bytes)
            }
            Self::SingleByte(_) if text.is_ascii() => Some(Cow::Borrowed(text.as_bytes())),
            Self::SingleByte(table) => {
                let reverse = table
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|&(_, code)| code != 0)
                    .map(|(index, code)| (u32::from(code), index as u8 + 0x80))
                    .collect::<HashMap<_, _>>();
                let mut bytes = Vec::with_capacity(text.len());
                for ch in text.chars() {
                    bytes.push(if ch.is_ascii() {
                        ch as u8
                    } else {
                        *reverse.get(&u32::from(ch))?
                    });
                }
                Some(Cow::Owned(bytes))
            }
        }
    }
}
