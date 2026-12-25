pub mod cli;
pub mod document;
pub mod encoding;
mod files;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod page_lines;
pub mod paths;
pub mod recovery;
pub mod search;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    fs,
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn request(q: &Value) -> Result<Value> {
    let get = |k: &str| q[k].as_str().unwrap_or("");
    let p = Path::new(get("path"));
    match get("op") {
        "stat" => files::stat(p),
        "open" => files::load(p, get("encoding"), q["offset"].as_u64()),
        "save" => files::save(
            p,
            get("stamp"),
            &files::encode(q["text"].as_str().ok_or("Missing text")?, get("encoding"))?,
        ),
        "folder" | "stream" | "cancel" | "find" => search::run(q, p),
        _ => Err("Unknown operation".into()),
    }
}
/// # Safety
/// Caller provides a valid NUL-terminated JSON string and releases the returned pointer once with rsp_free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsp_call(input: *const c_char) -> *mut c_char {
    let reply = std::panic::catch_unwind(|| {
        let data = unsafe { CStr::from_ptr(input) }.to_bytes();
        serde_json::from_slice(data)
            .map_err(Into::into)
            .and_then(|v| request(&v))
            .unwrap_or_else(|e| json!({"error":e.to_string()}))
    })
    .unwrap_or_else(|_| json!({"error":"Core failure"}));
    CString::new(reply.to_string()).unwrap().into_raw()
}
/// # Safety
/// ptr is a live allocation returned by rsp_call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsp_free(ptr: *mut c_char) {
    drop(unsafe { CString::from_raw(ptr) })
}
#[cfg(test)]
mod tests;
