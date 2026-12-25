//! Dates as the user's desktop writes them, and as the user asks for them.
use super::dialogs::{Question, ask};
use super::*;
use jiff::{ZonedDateTime, civil::Weekday};
use std::ffi::{CStr, CString};

const USUAL: &str = "yyyy-MM-dd HH:mm:ss";

/// The customs of LC_TIME, which only the C library knows.
struct Customs(libc::locale_t);

impl Customs {
    fn new() -> Option<Self> {
        let parts = libc::LC_TIME_MASK | libc::LC_CTYPE_MASK;
        [c"", c"C.UTF-8", c"C"].iter().find_map(|name| {
            // SAFETY: both strings end with a zero and the new locale belongs to us.
            let locale = unsafe { libc::newlocale(parts, name.as_ptr(), std::ptr::null_mut()) };
            (!locale.is_null()).then_some(Self(locale))
        })
    }

    fn setting(&self, item: libc::nl_item) -> String {
        // SAFETY: the string lives as long as the locale and is copied at once.
        unsafe { CStr::from_ptr(libc::nl_langinfo_l(item, self.0)) }
            .to_string_lossy()
            .into_owned()
    }

    fn write(&self, pattern: &str, time: &libc::tm) -> String {
        let pattern = CString::new(pattern).expect("a pattern without zeros");
        let mut text = [0u8; 256];
        // SAFETY: the call writes at most the given number of bytes.
        let size = unsafe {
            libc::strftime_l(
                text.as_mut_ptr().cast(),
                text.len(),
                pattern.as_ptr(),
                time,
                self.0,
            )
        };
        String::from_utf8_lossy(&text[..size]).trim().to_owned()
    }
}

impl Drop for Customs {
    fn drop(&mut self) {
        // SAFETY: nothing else holds this locale.
        unsafe { libc::freelocale(self.0) }
    }
}

// The settings hold the time with seconds, which a short time leaves out.
fn short_time(setting: &str) -> &'static str {
    if ["%r", "%I", "%l", "%p"].iter().any(|s| setting.contains(s)) {
        "%-I:%M %p"
    } else {
        "%H:%M"
    }
}

// There is no setting for a date in words. The short one tells the order.
fn long_date(setting: &str) -> &'static str {
    if !setting.is_ascii() {
        "%x"
    } else if setting.starts_with("%m") || setting.starts_with("%-m") || setting == "%D" {
        "%B %-d, %Y"
    } else {
        "%-d %B %Y"
    }
}

/// The date, short or in words, and the time of day.
pub(super) fn now(words: bool) -> Option<(String, String)> {
    let customs = Customs::new()?;
    let date = if words {
        long_date(&customs.setting(libc::D_FMT))
    } else {
        "%x"
    };
    let clock = short_time(&customs.setting(libc::T_FMT));
    // SAFETY: both structures belong to us and are complete after the calls.
    let time = unsafe {
        let mut time = std::mem::zeroed::<libc::tm>();
        let seconds = libc::time(std::ptr::null_mut());
        if libc::localtime_r(&seconds, &mut time).is_null() {
            return None;
        }
        time
    };
    Some((customs.write(date, &time), customs.write(clock, &time)))
}

/// The letters of Unicode date patterns, as on a Mac and in Notepad++. Names are English.
fn custom(format: &str, now: &ZonedDateTime) -> Option<String> {
    if format.is_empty() || format.chars().count() > 128 || format.contains(char::is_control) {
        return None;
    }
    let mut out = String::new();
    let mut rest = format.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '\'' {
            // Two quotes stand for one of them, inside of literal words and outside.
            let start = out.len();
            while let Some(c) = rest.next() {
                if c != '\'' {
                    out.push(c);
                } else if rest.next_if_eq(&'\'').is_some() {
                    out.push('\'');
                } else {
                    break;
                }
            }
            if out.len() == start {
                out.push('\'');
            }
            continue;
        }
        if !c.is_ascii_alphabetic() {
            out.push(c);
            continue;
        }
        let mut count = 1;
        while rest.next_if_eq(&c).is_some() {
            count += 1;
        }
        let name = |short: &str, long: &str| {
            let text = now.strftime(if count == 4 { long } else { short });
            let text = text.to_string();
            if count == 5 { text[..1].into() } else { text }
        };
        let hour = i64::from(now.hour());
        let number = match c {
            'y' if count == 2 => i64::from(now.year().rem_euclid(100)),
            'y' => i64::from(now.year()),
            'M' | 'L' if count > 2 => {
                out.push_str(&name("%b", "%B"));
                continue;
            }
            'M' | 'L' => i64::from(now.month()),
            'd' => i64::from(now.day()),
            'D' => i64::from(now.day_of_year()),
            'Q' => i64::from((now.month() + 2) / 3),
            'E' => {
                out.push_str(&name("%a", "%A"));
                continue;
            }
            'e' => i64::from(now.weekday().since(Weekday::Sunday)) + 1,
            'a' => {
                out.push_str(if hour < 12 { "AM" } else { "PM" });
                continue;
            }
            'H' => hour,
            'k' => (hour + 23) % 24 + 1,
            'K' => hour % 12,
            'h' => (hour + 11) % 12 + 1,
            'm' => i64::from(now.minute()),
            's' => i64::from(now.second()),
            'S' => {
                let digits = format!("{:09}", now.subsec_nanosecond());
                out.extend(digits.chars().chain(std::iter::repeat('0')).take(count));
                continue;
            }
            'z' | 'Z' | 'x' | 'X' => {
                let zone = match (c, count) {
                    ('z', _) => "%Z",
                    ('Z', 4..) | ('x' | 'X', 3..) => "%:z",
                    _ => "%z",
                };
                out.push_str(&now.strftime(zone).to_string());
                continue;
            }
            _ => return None,
        };
        out.push_str(&format!("{number:0count$}"));
    }
    (out.len() <= 1024).then_some(out)
}

/// The date and time for the document. Empty when the format of the user is not valid.
pub(in crate::editor) fn stamp(
    kind: Stamp,
    reverse: bool,
    turkish: bool,
    w: &mut Window,
    cx: &mut App,
) -> async_channel::Receiver<Option<String>> {
    let (sender, receiver) = async_channel::bounded(1);
    if !matches!(kind, Stamp::Custom) {
        let value = now(matches!(kind, Stamp::Long)).map(|(date, time)| {
            if reverse {
                format!("{time} {date}")
            } else {
                format!("{date} {time}")
            }
        });
        let _ = sender.try_send(value);
        return receiver;
    }
    // Beside the settings, as this only matters here.
    let file = session::folder().map(|folder| folder.join("date-format.txt"));
    let last = file
        .as_ref()
        .ok()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .filter(|format| custom(format, &ZonedDateTime::now()).is_some());
    let last = last.unwrap_or_else(|| USUAL.into());
    let tr = i18n::labels(turkish);
    let answer = ask(
        Question {
            title: tr("Insert Date and Time"),
            detail: tr(
                "Use a date pattern such as yyyy-MM-dd HH:mm:ss. Put literal words in single quotes.",
            ),
            label: tr("Date and time format"),
            value: &last,
            selected: 0..last.len(),
            confirm: tr("Insert"),
            cancel: tr("Cancel"),
        },
        w,
        cx,
    );
    cx.background_spawn(async move {
        let format = answer.recv().await.ok().flatten();
        let value = format.map(|format| {
            let value = custom(&format, &ZonedDateTime::now());
            if value.is_some()
                && let Ok(file) = file
            {
                let _ = std::fs::write(file, format);
            }
            value.unwrap_or_default()
        });
        let _ = sender.send(value).await;
    })
    .detach();
    receiver
}

#[cfg(test)]
mod tests {
    use super::{USUAL, ZonedDateTime, custom, long_date, now, short_time};

    #[test]
    fn unicode_patterns_give_english_dates() {
        let time: ZonedDateTime = "2026-12-05T00:07:09.25+01:00[Europe/Berlin]"
            .parse()
            .unwrap();
        for (format, expected) in [
            (USUAL, "2026-12-05 00:07:09"),
            ("EEEE, d MMMM y", "Saturday, 5 December 2026"),
            ("EEE dd MMM yy", "Sat 05 Dec 26"),
            ("h:mm a 'o''clock' ''", "12:07 AM o'clock '"),
            ("HHmmss.SSS", "000709.250"),
            ("K k D Q MMMMM", "0 24 339 4 D"),
            ("XXX Z", "+01:00 +0100"),
            ("Çığ / 2", "Çığ / 2"),
        ] {
            assert_eq!(custom(format, &time).as_deref(), Some(expected), "{format}");
        }
        for bad in ["", "J", "yyyy\n", &"y".repeat(129)] {
            assert_eq!(custom(bad, &time), None);
        }
    }

    #[test]
    fn short_and_long_forms_follow_the_locale() {
        // The settings of en_US, tr_TR and ja_JP.
        assert_eq!(short_time("%r"), "%-I:%M %p");
        assert_eq!(short_time("%T"), "%H:%M");
        assert_eq!(long_date("%m/%d/%Y"), "%B %-d, %Y");
        assert_eq!(long_date("%d-%m-%Y"), "%-d %B %Y");
        assert_eq!(long_date("%Y年%m月%d日"), "%x");
        let (date, time) = now(true).unwrap();
        assert!(!date.is_empty() && time.contains(':'));
    }
}
