//! Offline smoke test. Use two trusted, locally built bundles. No Launch Services changes.
#![cfg(target_os = "macos")]

use rspad::recovery::{Session, Store};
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
    assert!(!restored.fallback);
    assert_eq!(restored.session.tabs[0].draft.as_deref(), Some(draft));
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
    let profile = home.join("profile");
    let backup = home.join("previous.app");
    let version = |program: &Path| run(program, &["--version"], home);
    let associations = || run(&exe, &["--list-file-associations"], home);

    copy(&new, &installed);
    let candidate = version(&exe);
    run(&exe, &["--cli", "--install"], home);
    assert_eq!(version(&link), candidate);
    let fresh = Store::open(home.join("fresh")).unwrap();
    assert!(fresh.session.tabs.is_empty());
    assert!(fresh.store.shortcuts().unwrap().is_empty());
    drop(fresh);
    std::fs::rename(&installed, home.join("clean.app")).unwrap();

    copy(&old, &installed);
    let previous = version(&link);
    assert_ne!(previous, candidate);
    let original_types = associations();
    let draft: Session<String> = serde_json::from_value(serde_json::json!({
        "tabs":[{"title":"Untitled 1","wrap":true,"cursor":[0,0],"draft":"İstanbul 🦀"}],
        "active":0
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
    check_profile(&profile, "Edited after upgrade");
    check_profile(&snapshot, "İstanbul 🦀");
}
