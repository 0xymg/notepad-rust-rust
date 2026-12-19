use super::*;
use files::*;
#[test]
fn fidelity() {
    for (c, s) in [
        ("UTF-8", "İ🇹🇷e\u{301}"),
        ("UTF-8 BOM", "🙂"),
        ("UTF-16 BE", "ç😈"),
        ("UTF-16 LE", "ğ💡"),
        ("Windows-1254", "İğŞı"),
        ("Windows-1252", "É€"),
    ] {
        let text = format!("{s}\r\nB\rC\nD");
        let bytes = encode(&text, c).unwrap();
        let (read, _) = decode(&bytes, c).unwrap();
        assert_eq!(text, read);
        assert_eq!(bytes, encode(&read, c).unwrap());
        let edit = read.replace('B', "new");
        assert_eq!(
            decode(&encode(&edit, c).unwrap(), c).unwrap().0,
            format!("{s}\r\nnew\rC\nD")
        );
    }
    assert!(encode("🙂", "Windows-1252").is_err());
    for b in [&[255, 254, 1][..], &[0], &[255, 254, 0, 216], &[0xff]] {
        assert!(decode(b, "").is_err());
    }
}
#[test]
fn safety() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("text");
    let a = save(&p, "", b"old").unwrap();
    let stamp = a["stamp"].as_str().unwrap();
    let b = save(&p, stamp, b"new").unwrap();
    assert!(save(&p, stamp, b"lost").is_err());
    assert!(save(&p, "", b"oops").is_err());
    assert!(save(&p.join("no"), "", b"fail").is_err());
    assert_eq!(fs::read(&p).unwrap(), b"new");
    assert_eq!(stat(&p).unwrap(), b);
    let link = d.path().join("link");
    std::os::unix::fs::symlink(&p, &link).unwrap();
    assert!(save(&link, b["stamp"].as_str().unwrap(), b"lost").is_err());
    fs::hard_link(&p, d.path().join("hard")).unwrap();
    assert!(save(&p, stat(&p).unwrap()["stamp"].as_str().unwrap(), b"lost").is_err());
}
#[test]
fn search_modes() {
    let mut q = json!({"op":"find","text":"😀Şş","query":"(Ş)","mode":"Regex","replacement":"$1!"});
    assert_eq!(
        request(&q).unwrap()["matches"],
        json!([[2, 1, "Ş!"], [3, 1, "ş!"]])
    );
    q["query"] = json!("^|$");
    assert_eq!(request(&q).unwrap()["matches"][1][0], 4);
    q["query"] = json!("(");
    assert!(request(&q).is_err());
}
#[test]
fn pages() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huge");
    let text = format!("{}😀test{}", "x".repeat(PAGE - 1), "a".repeat(4 * PAGE));
    fs::write(&p, &text).unwrap();
    let a = load(&p, "", None).unwrap();
    assert_eq!(a["next"], PAGE + 3);
    assert_eq!(
        request(&json!({"op":"stream","path":p,"query":"😀test"})).unwrap()["offset"],
        PAGE - 1
    );
    assert!(
        request(&json!({"op":"stream","path":p,"query":"test","id":9})).unwrap()["offset"]
            .is_null()
    );
    assert_eq!(
        load(&p, "", Some(PAGE as u64 + 3)).unwrap()["text"]
            .as_str()
            .unwrap()
            .len(),
        PAGE
    );
}
#[test]
fn folder_rules() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("keep.txt"), "start\nİstanbul\n").unwrap();
    fs::write(p.join("bin"), b"\x00stanbul").unwrap();
    fs::write(p.join("file.tmp"), "stanbul").unwrap();
    fs::write(p.join(".gitignore"), "*.tmp").unwrap();
    std::os::unix::fs::symlink(p, p.join("recursive")).unwrap();
    let mut q = json!({"op":"folder","path":p,"query":"stanbul"});
    let out = request(&q).unwrap();
    assert_eq!(out["results"].as_array().unwrap().len(), 1);
    assert_eq!(out["results"][0]["line"], 2);
    q["id"] = json!(123);
    assert!(request(&q).is_err());
}
#[test]
fn preserve_permissions_and_reject_failed_write() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("f");
    fs::write(&p, "abc").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    let stamp = stat(&p).unwrap();
    save(&p, stamp["stamp"].as_str().unwrap(), b"one").unwrap();
    assert_eq!(
        fs::metadata(&p).unwrap().permissions().mode() & 0o777,
        0o640
    );
    fs::set_permissions(&p, fs::Permissions::from_mode(0o440)).unwrap();
    assert!(save(&p, stat(&p).unwrap()["stamp"].as_str().unwrap(), b"two").is_err());
    assert_eq!(fs::read(&p).unwrap(), b"one");
}

#[test]
fn every_menu_encoding_can_be_saved_and_reopened() {
    use crate::{document::Source, encoding::Encoding};
    let dir = tempfile::tempdir().unwrap();
    let mut source = Source::new_utf8(&dir.path().join("roundtrip")).unwrap();
    for &enc in Encoding::ALL {
        let name = enc.label();
        assert_eq!(Encoding::from_label(name), Some(enc));
        source.save_as_encoding("note\r\n", name).unwrap();
        let (file, text) = Source::open_with_hint(source.path(), source.legacy_hint()).unwrap();
        assert_eq!(file.encoding(), name);
        assert_eq!(text, "note\r\n");
    }
    assert!(decode(b"abc", "unsupported").is_err());
    assert_eq!(
        decode(&[0xfe, 0xff, 0, 65], "Windows-1251").unwrap(),
        ("A".into(), "UTF-16 BE".into())
    );
    assert_eq!(decode(&[65, 0], "UTF-16 LE").unwrap().0, "A");
}

#[test]
fn legacy_scripts_preserve_text_and_reject_lossy_saves() {
    for (name, text) in [
        ("Windows-1251", "Привет"),
        ("Windows-1253", "Καλημέρα"),
        ("Windows-1256", "مرحبا"),
        ("Shift_JIS", "日本語"),
        ("GB18030", "汉语"),
        ("Big5", "漢語"),
        ("EUC-KR", "한글"),
        ("Macintosh", "café"),
    ] {
        assert_eq!(decode(&encode(text, name).unwrap(), name).unwrap().0, text);
    }
    assert!(decode(&[0x82], "Shift_JIS").is_err());
    assert!(encode("¥", "Shift_JIS").is_err());
    assert!(encode("ÿþabc", "Windows-1252").is_err());
}
