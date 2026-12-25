//! Clipboard content that is not plain text.
use super::*;
use gpui_platform_linux::nrr;

const BINARY: &str = "application/octet-stream";

pub(in crate::editor) fn copy(bytes: &[u8], cx: &mut App) -> bool {
    // Programs that only take text get some when the bytes are text.
    let text = std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
        .unwrap_or_default();
    let item = ClipboardItem::new_string(text.to_owned());
    nrr::write_clipboard(BINARY, bytes.to_vec(), || cx.write_to_clipboard(item));
    true
}

/// Empty when the clipboard has none of these formats.
pub(in crate::editor) fn read(format: Format, cx: &App) -> Vec<u8> {
    let formats: &[&str] = match format {
        Format::Html => &["text/html"],
        Format::Rtf => &["text/rtf", "application/rtf"],
        Format::Binary | Format::Hex => &[
            BINARY,
            "text/plain;charset=utf-8",
            "UTF8_STRING",
            "text/plain",
        ],
    };
    let ask = || {
        cx.read_from_clipboard();
    };
    nrr::read_clipboard(formats, ask).unwrap_or_default()
}
