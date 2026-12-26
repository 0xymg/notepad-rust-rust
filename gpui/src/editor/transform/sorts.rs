use std::cmp::Ordering;
use std::hash::{BuildHasher, RandomState};

fn integer(line: &str) -> Option<(i8, &str)> {
    let token = line.split_whitespace().next()?;
    let (sign, digits) = if let Some(rest) = token.strip_prefix('-') {
        (-1, rest)
    } else {
        (1, token.strip_prefix('+').unwrap_or(token))
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    Some((if digits.is_empty() { 0 } else { sign }, digits))
}

fn compare_integer(a: (i8, &str), b: (i8, &str)) -> Ordering {
    let magnitude = || a.1.len().cmp(&b.1.len()).then_with(|| a.1.cmp(b.1));
    a.0.cmp(&b.0).then_with(|| {
        if a.0 < 0 {
            magnitude().reverse()
        } else {
            magnitude()
        }
    })
}

pub(super) fn integers(rows: &mut [&str], descending: bool) {
    let mut keys: Vec<_> = rows.iter().map(|&line| (integer(line), line)).collect();
    keys.sort_by(|a, b| match (a.0, b.0) {
        (Some(a), Some(b)) if descending => compare_integer(b, a),
        (Some(a), Some(b)) => compare_integer(a, b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    });
    for (row, (_, value)) in rows.iter_mut().zip(keys) {
        *row = value;
    }
}

#[cfg(target_os = "macos")]
mod localized {
    use std::{cmp::Ordering, ffi::c_void, ptr::NonNull};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            allocator: *const c_void,
            bytes: *const u8,
            count: isize,
            encoding: u32,
            external_representation: u8,
        ) -> *mut c_void;
        fn CFStringCompare(a: *const c_void, b: *const c_void, flags: usize) -> isize;
        fn CFRelease(value: *const c_void);
    }

    pub(super) struct StringRef(NonNull<c_void>);

    impl StringRef {
        pub(super) fn new(text: &str) -> Option<Self> {
            const UTF8: u32 = 0x0800_0100;
            let count = isize::try_from(text.len()).ok()?;
            // Core Foundation copies the supplied UTF-8 bytes before returning.
            NonNull::new(unsafe {
                CFStringCreateWithBytes(std::ptr::null(), text.as_ptr(), count, UTF8, 0)
            })
            .map(Self)
        }

        pub(super) fn compare(&self, other: &Self) -> Ordering {
            const LOCALIZED: usize = 1 << 5;
            // Both retained string references are live for the duration of the comparison.
            unsafe { CFStringCompare(self.0.as_ptr(), other.0.as_ptr(), LOCALIZED).cmp(&0) }
        }
    }

    impl Drop for StringRef {
        fn drop(&mut self) {
            // Each successful creation returns one owned reference.
            unsafe { CFRelease(self.0.as_ptr()) }
        }
    }
}

#[cfg(target_os = "linux")]
mod localized {
    use std::{
        cmp::Ordering,
        ffi::{CString, c_char},
    };

    unsafe extern "C" {
        fn strxfrm_l(
            to: *mut c_char,
            from: *const c_char,
            size: usize,
            locale: libc::locale_t,
        ) -> usize;
    }

    /// The order of the user's language, from LC_COLLATE.
    struct Order(libc::locale_t);

    impl Order {
        fn new() -> Option<Self> {
            // SAFETY: the empty name stands for the settings of the user.
            let order = unsafe {
                libc::newlocale(libc::LC_COLLATE_MASK, c"".as_ptr(), std::ptr::null_mut())
            };
            (!order.is_null()).then_some(Self(order))
        }
    }

    impl Drop for Order {
        fn drop(&mut self) {
            // SAFETY: nothing else holds this locale.
            unsafe { libc::freelocale(self.0) }
        }
    }

    /// Bytes that compare like the text does in this order.
    pub(super) struct StringRef(Vec<u8>);

    impl StringRef {
        pub(super) fn new(text: &str) -> Option<Self> {
            thread_local! { static ORDER: Option<Order> = Order::new(); }
            // A zero would end the text early.
            let text = CString::new(text).ok()?;
            ORDER.with(|order| {
                let order = order.as_ref()?.0;
                let mut key = vec![0u8; text.count_bytes() * 3 + 16];
                loop {
                    // SAFETY: the call writes at most the given number of bytes.
                    let size = unsafe {
                        strxfrm_l(key.as_mut_ptr().cast(), text.as_ptr(), key.len(), order)
                    };
                    if size < key.len() {
                        key.truncate(size);
                        key.shrink_to_fit();
                        return Some(Self(key));
                    }
                    key.resize(size.checked_add(1)?, 0);
                }
            })
        }

        pub(super) fn compare(&self, other: &Self) -> Ordering {
            self.0.cmp(&other.0)
        }
    }
}

pub(super) fn locale(rows: &mut [&str], descending: bool) {
    if let Some(mut keys) = rows
        .iter()
        .map(|&line| localized::StringRef::new(line).map(|key| (key, line)))
        .collect::<Option<Vec<_>>>()
    {
        keys.sort_by(|a, b| {
            if descending {
                b.0.compare(&a.0)
            } else {
                a.0.compare(&b.0)
            }
        });
        for (row, (_, line)) in rows.iter_mut().zip(keys) {
            *row = line;
        }
        return;
    }
    rows.sort_by(|a, b| if descending { b.cmp(a) } else { a.cmp(b) });
}

pub(super) fn shuffle(rows: &mut [&str]) {
    let random = RandomState::new();
    let mut counter = 0u64;
    for n in (2..=rows.len()).rev() {
        let bound = n as u64;
        let cutoff = u64::MAX - u64::MAX % bound;
        let index = loop {
            let value = random.hash_one(counter);
            counter = counter.wrapping_add(1);
            if value < cutoff {
                break (value % bound) as usize;
            }
        };
        rows.swap(index, n - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_order_is_exact_and_keeps_equal_and_non_integer_lines_stable() {
        let mut rows = [
            "2.5",
            "9007199254740993",
            "-005",
            "text",
            "-5 same",
            "9007199254740992",
            "-0",
            "+0",
        ];
        integers(&mut rows, false);
        assert_eq!(
            rows,
            [
                "-005",
                "-5 same",
                "-0",
                "+0",
                "9007199254740992",
                "9007199254740993",
                "2.5",
                "text"
            ]
        );
        integers(&mut rows, true);
        assert_eq!(
            rows,
            [
                "9007199254740993",
                "9007199254740992",
                "-0",
                "+0",
                "-005",
                "-5 same",
                "2.5",
                "text"
            ]
        );
    }

    #[test]
    fn localized_sort_and_random_order_keep_the_same_rows() {
        let mut rows = ["a", "å", "b", "b", "z"];
        locale(&mut rows, false);
        assert!(rows.iter().position(|&s| s == "a") < rows.iter().position(|&s| s == "b"));
        let ascending = rows;
        locale(&mut rows, true);
        assert!(rows.into_iter().eq(ascending.into_iter().rev()));
        shuffle(&mut rows);
        rows.sort_unstable();
        assert_eq!(rows, ["a", "b", "b", "z", "å"]);
    }
}
