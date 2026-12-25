//! Stand-ins for the AppKit helpers in `mac/` on other platforms.
//!
//! Each function keeps the callback contract of its Objective-C counterpart:
//! a reply that owns a boxed sender is invoked exactly once so nothing leaks.
//! Commands that need a native panel report failure or cancellation.
use std::ffi::{c_char, c_void};

#[unsafe(no_mangle)]
extern "C" fn nrr_copy_binary(_: *const u8, _: usize) -> i32 {
    0
}

#[unsafe(no_mangle)]
extern "C" fn nrr_paste_source(
    _: i32,
    _: *mut c_void,
    _: extern "C" fn(*mut c_void, *const u8, usize),
) {
}

#[unsafe(no_mangle)]
extern "C" fn nrr_insert_date(
    _: i32,
    context: *mut c_void,
    reply: extern "C" fn(*mut c_void, *const c_char),
) {
    reply(context, std::ptr::null());
}

#[unsafe(no_mangle)]
extern "C" fn nrr_set_floating(_: *mut c_void, _: i32) -> i32 {
    0
}

#[unsafe(no_mangle)]
extern "C" fn nrr_show_about(_: *const c_char, _: i32) {}

#[unsafe(no_mangle)]
extern "C" fn nrr_show_debug(_: *const c_char, _: usize, _: usize, _: i32, _: i32) {}

#[unsafe(no_mangle)]
extern "C" fn nrr_launch_document(
    _: *const c_char,
    _: *const c_char,
    context: *mut c_void,
    reply: extern "C" fn(*mut c_void, i32),
) {
    // Any status other than 0, 1 or 2 reads as "could not open".
    reply(context, -1);
}

#[unsafe(no_mangle)]
extern "C" fn nrr_choose_document(
    _: *const c_char,
    context: *mut c_void,
    reply: extern "C" fn(*mut c_void, *const c_char),
) {
    reply(context, std::ptr::null());
}
