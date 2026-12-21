//! Offline smoke test. Use two trusted, locally built bundles. No Launch Services changes.
#![cfg(target_os = "macos")]

use rspad::recovery::{Layout, Session, Store};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(program: &Path, args: &[&str], home: &Path) -> Vec<u8> {
    let output = Command::new(program)
        .args(args)
        .env("HOME", home)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{program:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn copy(from: &Path, to: &Path) {
    assert!(!to.exists());
    assert!(
        Command::new("/usr/bin/ditto")
            .arg(from)
            .arg(to)
            .status()
            .unwrap()
            .success()
    );
}

fn check_profile(dir: &Path, draft: &str) {
    let restored = Store::open(dir.to_owned()).unwrap();
    assert!(restored.enabled && !restored.fallback);
    assert_eq!(restored.session.tabs.len(), 2);
    assert_eq!(restored.session.tabs[0].draft.as_deref(), Some(draft));
    assert_eq!(restored.session.tabs[1].draft.as_deref(), Some(""));
    assert_eq!(restored.session.active, 1);
    assert_eq!(
        restored.session.layout,
        Some(Layout::Split { left: 0, right: 1 })
    );
    assert_eq!(restored.session.groups.right, [1]);
    assert!(restored.store.preferences().unwrap().turkish);
    assert_eq!(
        restored.store.shortcuts().unwrap()["nrr.run.Example"],
        "cmd-alt-e"
    );
}

#[test]
#[ignore = "requires two local macOS app bundles"]
fn offline_upgrade_and_rollback() {
    let old = PathBuf::from(std::env::var_os("NRR_UPGRADE_FROM").expect("previous app"));
    let new = PathBuf::from(std::env::var_os("NRR_UPGRADE_TO").expect("candidate app"));
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let installed = home.join("NotepadRR.app");
    let exe = installed.join("Contents/MacOS/NotepadRR");
    let link = home.join(".local/bin/nrr");
    let profile = home.join("Library/Application Support/me.ymg.notepadrr");
    let backup = home.join("previous.app");
    let version = |program: &Path| run(program, &["--version"], home);
    let associations = || run(&exe, &["--list-file-associations"], home);

    copy(&new, &installed);
    let candidate = version(&exe);
    run(&exe, &["--cli", "--install"], home);
    assert_eq!(version(&link), candidate);
    assert!(!profile.exists(), "CLI setup must leave recovery untouched");
    let fresh = Store::open(profile.clone()).unwrap();
    assert!(fresh.enabled && !fresh.fallback);
    assert!(fresh.session.tabs.is_empty());
    assert!(fresh.store.shortcuts().unwrap().is_empty());
    drop(fresh);
    std::fs::rename(&profile, home.join("clean-profile")).unwrap();
    std::fs::rename(&installed, home.join("clean.app")).unwrap();

    copy(&old, &installed);
    let previous = version(&link);
    assert_ne!(previous, candidate);
    let original_types = associations();
    let draft: Session<String> = serde_json::from_value(serde_json::json!({
        "tabs":[
            {"title":"Untitled 1","wrap":true,"cursor":[0,0],"draft":"İstanbul 🦀"},
            {"title":"Untitled 2","wrap":false,"cursor":[0,0],"draft":""}
        ],
        "active":1, "layout":{"Split":{"left":0,"right":1}}, "groups":{"right":[1]}
    }))
    .unwrap();
    {
        let store = Store::open(profile.clone()).unwrap().store;
        let mut prefs = store.preferences().unwrap();
        prefs.turkish = true;
        store.save_preferences(prefs).unwrap();
        store
            .save_shortcuts(&[("nrr.run.Example".into(), "cmd-alt-e".into())].into())
            .unwrap();
        store.checkpoint(1, draft, false).unwrap();
    }
    let snapshot = home.join("before");
    copy(&profile, &snapshot);
    std::fs::rename(&installed, &backup).unwrap();
    copy(&new, &installed);
    assert_eq!(version(&link), candidate);
    assert_eq!(associations(), original_types);
    check_profile(&profile, "İstanbul 🦀");
    let mut draft = Store::open(profile.clone()).unwrap().session;
    draft.tabs[0].draft = Some("Edited after upgrade".into());
    Store::open(profile.clone())
        .unwrap()
        .store
        .checkpoint(2, draft, false)
        .unwrap();

    std::fs::rename(&installed, home.join("candidate.app")).unwrap();
    std::fs::rename(&backup, &installed).unwrap();
    assert_eq!(version(&link), previous);
    assert_eq!(associations(), original_types);
    // Preserve new work before restoring the backup. Neither snapshot may
    // depend on the other or be merged into an existing profile directory.
    let newer = home.join("candidate-profile");
    std::fs::rename(&profile, &newer).unwrap();
    copy(&snapshot, &profile);
    check_profile(&profile, "İstanbul 🦀");
    check_profile(&newer, "Edited after upgrade");
    check_profile(&snapshot, "İstanbul 🦀");
    std::fs::rename(&installed, home.join("rolled-back.app")).unwrap();
    std::fs::rename(home.join("candidate.app"), &installed).unwrap();
    std::fs::rename(&profile, home.join("restored-profile")).unwrap();
    std::fs::rename(&newer, &profile).unwrap();
    assert_eq!(version(&link), candidate);
    assert_eq!(associations(), original_types);
    check_profile(&profile, "Edited after upgrade");
}
