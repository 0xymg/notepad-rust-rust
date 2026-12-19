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

#[test]
fn turkish_iso_and_dos_are_distinct_exact_code_pages() {
    let letters = "ĞİŞğış";
    for (name, bytes) in [
        ("ISO-8859-9", [0xd0, 0xdd, 0xde, 0xf0, 0xfd, 0xfe]),
        ("DOS-857", [0xa6, 0x98, 0x9e, 0xa7, 0x8d, 0x9f]),
    ] {
        assert_eq!(decode(&bytes, name).unwrap(), (letters.into(), name.into()));
        assert_eq!(encode(letters, name).unwrap(), bytes);
        assert!(encode("🌍", name).is_err());
    }
    assert_eq!(decode(&[0x80], "ISO-8859-9").unwrap().0, "\u{80}");
    assert_eq!(decode(&[0x80], "Windows-1254").unwrap().0, "€");
    assert!(encode("€", "ISO-8859-9").is_err());
    assert_eq!(encode("€", "DOS-858").unwrap(), [0xd5]);
    assert_eq!(encode("╔═╗", "DOS-437").unwrap(), [0xc9, 0xcd, 0xbb]);
    assert_eq!(encode("Łą", "ISO-8859-2").unwrap(), [0xa3, 0xb1]);
    for byte in [0xd5, 0xe7, 0xf2] {
        assert!(decode(&[byte], "DOS-857").is_err());
    }
    assert!(encode("ï»¿", "ISO-8859-9").is_err());
}

#[test]
fn nordic_and_ukrainian_encodings_preserve_distinct_letters() {
    for (name, letters, bytes) in [
        ("ISO-8859-10", "ĀŋĐŠ", &[0xc0, 0xbf, 0xa9, 0xaa][..]),
        (
            "KOI8-U",
            "ҐґЄєІіЇї",
            &[0xbd, 0xad, 0xb4, 0xa4, 0xb6, 0xa6, 0xb7, 0xa7][..],
        ),
    ] {
        assert_eq!(decode(bytes, name).unwrap(), (letters.into(), name.into()));
        assert_eq!(encode(letters, name).unwrap(), bytes);
        assert!(encode("🌍", name).is_err());
    }
}

#[test]
fn single_byte_choices_round_trip_all_assigned_non_nul_bytes() {
    use crate::encoding::Encoding;
    for codec in Encoding::ALL {
        let name = codec.label();
        if !name.starts_with("ISO-8859-") && !name.starts_with("DOS-") && !name.starts_with("KOI8-")
        {
            continue;
        }
        let expected_holes = match name {
            "ISO-8859-3" => 7,
            "ISO-8859-6" => 45,
            "ISO-8859-7" | "DOS-857" => 3,
            "ISO-8859-8" => 36,
            "DOS-869" => 9,
            _ => 0,
        };
        let assigned = (1..=u8::MAX)
            .filter(|&byte| decode(&[byte], name).is_ok())
            .collect::<Vec<_>>();
        assert_eq!(assigned.len(), 255 - expected_holes, "{name}");
        let (text, reported) = decode(&assigned, name).unwrap();
        assert_eq!(reported, name);
        assert_eq!(encode(&text, name).unwrap(), assigned, "{name}");
        assert!(decode(&[0], name).is_err(), "{name}");
        assert!(encode("\u{fffd}", name).is_err(), "{name}");
    }
}

#[test]
fn lossy_conversion_leaves_turkish_source_untouched() {
    use crate::document::Source;
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("text.txt");
    let original = [0x98, 0x61, 0x0d, 0x0a, 0xa7];
    fs::write(&path, original).unwrap();
    let (mut source, text) = Source::open_with_hint(&path, "DOS-857").unwrap();
    assert_eq!(text, "İa\r\nğ");
    source.save(&text).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    let stamp = source.stamp().to_owned();
    assert!(source.save_as_encoding("İa\r\nğ😀", "ISO-8859-9").is_err());
    assert_eq!(source.stamp(), stamp);
    assert_eq!(source.encoding(), "DOS-857");
    assert_eq!(fs::read(&path).unwrap(), original);
    source.save_as_encoding(&text, "ISO-8859-9").unwrap();
    assert_eq!(fs::read(&path).unwrap(), [0xdd, 0x61, 0x0d, 0x0a, 0xf0]);
}

#[test]
fn thai_and_simplified_chinese_preserve_exact_code_page_choices() {
    for (name, value, bytes) in [
        (
            "TIS-620",
            "ภาษาไทย",
            &[0xc0, 0xd2, 0xc9, 0xd2, 0xe4, 0xb7, 0xc2][..],
        ),
        ("GB2312", "汉语", &[0xba, 0xba, 0xd3, 0xef][..]),
    ] {
        assert_eq!(
            decode(bytes, name).unwrap(),
            (value.to_string(), name.to_string())
        );
        assert_eq!(encode(value, name).unwrap(), bytes);
        assert!(encode("🦀", name).is_err());
    }
    assert_eq!(decode(&[0x80], "Windows-874").unwrap().0, "€");
    assert_eq!(decode(&[0x80], "TIS-620").unwrap().0, "\u{80}");
    assert!(encode("€", "TIS-620").is_err());
    assert!(decode(&[0xa0], "TIS-620").is_err());
    assert!(decode(&[0x81, 0x40], "GB2312").is_err());
    assert_eq!(decode(&[0x81, 0x40], "GB18030").unwrap().0, "丂");
}
