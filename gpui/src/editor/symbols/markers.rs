//! Shared with the staged text painter by scripts/gpui-views.py.
pub(super) const EOL: u8 = 1;
pub(super) const NON_PRINTING: u8 = 2;
pub(super) const CONTROLS: u8 = 4;
pub(super) const WRAP: u8 = 8;
pub(super) const ALL: u8 = EOL | NON_PRINTING | CONTROLS;

// These functions execute in the GPUI renderer and are tested here.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn end(
    mask: u8,
    soft_wrap: bool,
    newline: bool,
    crlf: bool,
    classic: bool,
) -> Option<&'static str> {
    if soft_wrap {
        return (mask & WRAP != 0).then_some("↩");
    }
    if mask & EOL == 0 || !newline {
        return None;
    }
    Some(if classic {
        "CR"
    } else if crlf {
        "CRLF"
    } else {
        "LF"
    })
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn interior(mask: u8, c: char) -> Option<&'static str> {
    if c == '\r' {
        return (mask & EOL != 0).then_some("␍");
    }
    if mask & CONTROLS != 0 {
        const PICTURES: [&str; 32] = [
            "␀", "␁", "␂", "␃", "␄", "␅", "␆", "␇", "␈", "␉", "␊", "␋", "␌", "␍", "␎", "␏", "␐",
            "␑", "␒", "␓", "␔", "␕", "␖", "␗", "␘", "␙", "␚", "␛", "␜", "␝", "␞", "␟",
        ];
        match c {
            '\t' | '\n' => return None,
            '\0'..='\u{1f}' => return Some(PICTURES[c as usize]),
            '\u{7f}' => return Some("␡"),
            '\u{85}' => return Some("↵"),
            '\u{2028}' => return Some("↳"),
            '\u{2029}' => return Some("¶"),
            '\u{80}'..='\u{9f}' => return Some("◇"),
            _ => {}
        }
    }
    if mask & NON_PRINTING == 0 {
        return None;
    }
    match c {
        '\u{a0}' | '\u{202f}' => Some("°"),
        '\u{ad}' => Some("¬"),
        '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{205f}' | '\u{3000}' => Some("␣"),
        '\u{200b}'..='\u{200d}' | '\u{2060}'..='\u{2064}' | '\u{feff}' => Some("⋄"),
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
            Some("◊")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_endings_soft_wraps_and_unterminated_rows() {
        assert_eq!(end(ALL, false, true, false, false), Some("LF"));
        assert_eq!(end(ALL, false, true, true, false), Some("CRLF"));
        assert_eq!(end(ALL, false, true, false, true), Some("CR"));
        assert_eq!(end(ALL, false, true, true, true), Some("CR"));
        assert_eq!(end(ALL, false, false, false, false), None);
        assert_eq!(end(ALL, true, true, false, false), None);
        assert_eq!(end(WRAP, true, true, false, false), Some("↩"));
        assert_eq!(end(WRAP, false, true, false, false), None);
    }

    #[test]
    fn control_and_invisible_groups_are_independent() {
        for c in [
            '\u{1}', '\u{1b}', '\u{7f}', '\u{85}', '\u{2028}', '\u{2029}',
        ] {
            assert!(interior(CONTROLS, c).is_some());
            assert!(interior(NON_PRINTING, c).is_none());
        }
        for c in [
            '\u{a0}', '\u{ad}', '\u{200b}', '\u{feff}', '\u{2066}', '\u{202e}',
        ] {
            assert!(interior(NON_PRINTING, c).is_some());
            assert!(interior(CONTROLS, c).is_none());
        }
        for c in ['A', '\n', '\t', ' ', 'ı', '🦀', '\u{301}'] {
            assert!(interior(ALL, c).is_none());
        }
        assert_eq!(interior(EOL, '\r'), Some("␍"));
    }
}
