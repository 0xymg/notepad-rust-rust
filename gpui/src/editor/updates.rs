//! One background check per launch, shared with the manual menu command.
use super::*;
use semver::Version;
use serde_json::Value;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/0xymg/notepadrr/releases";
#[cfg(all(target_os = "linux", not(feature = "diagnostics")))]
const FEED: &str = "https://api.github.com/repos/0xymg/notepadrr/releases";
// Every system and processor has its own file. Only offer the one that fits.
const INSTALLER: &str = match (cfg!(target_os = "linux"), cfg!(target_arch = "x86_64")) {
    (false, true) => "-x86_64-notarized.dmg",
    (false, false) => "-arm64-notarized.dmg",
    (true, true) => "-linux-x86_64.AppImage",
    (true, false) => "-linux-arm64.AppImage",
};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ResultKind {
    Available(String),
    Current,
    NoMatch,
    Unpublished,
    Incomplete,
    Failed,
}

fn is_candidate(version: &Version) -> bool {
    version.pre.as_str().strip_prefix("rc.").is_some_and(|n| {
        !n.starts_with('0') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
    })
}

fn published_version(item: &Value) -> Option<(Version, &str)> {
    if item["draft"] != false {
        return None;
    }
    let tag = item["tag_name"].as_str()?;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    let prerelease = !version.pre.is_empty();
    (item["prerelease"].as_bool()? == prerelease).then_some((version, tag))
}

// Only advertise release artifacts that follow the notarization script's
// naming convention. The banner opens the fixed GitHub release page. Asset
// names and upload states indicate availability, not signature validity.
fn has_installer(item: &Value, version: &Version) -> bool {
    let Some(assets) = item["assets"].as_array() else {
        return false;
    };
    let uploaded =
        |a: &&Value| a["state"] == "uploaded" && a["size"].as_u64().is_some_and(|n| n > 0);
    let names = assets
        .iter()
        .filter(uploaded)
        .filter_map(|a| a["name"].as_str())
        .collect::<std::collections::HashSet<_>>();
    let prefix = format!("NotepadRR-{version}-");
    names.iter().any(|name| {
        let Some(build) = name
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(INSTALLER))
        else {
            return false;
        };
        !build.starts_with('0')
            && build.bytes().all(|b| b.is_ascii_digit())
            && build.parse::<u64>().is_ok()
            && names.contains(format!("{name}.sha256").as_str())
    })
}

fn interpret(status: isize, body: &[u8], installed: &str) -> ResultKind {
    if status == 404 {
        return ResultKind::Unpublished;
    }
    if status != 200 {
        return ResultKind::Failed;
    }
    let (Ok(data), Ok(local)) = (
        serde_json::from_slice::<Value>(body),
        Version::parse(installed),
    ) else {
        return ResultKind::Failed;
    };
    let candidate = is_candidate(&local);
    let items = if candidate {
        let Some(list) = data.as_array() else {
            return ResultKind::Failed;
        };
        if list.is_empty() {
            return ResultKind::Unpublished;
        }
        list.as_slice()
    } else {
        std::slice::from_ref(&data)
    };
    let mut fallback = ResultKind::Failed;
    let mut best: Option<(Version, &str)> = None;
    for item in items {
        let Some((version, tag)) = published_version(item) else {
            continue;
        };
        // A valid list can contain only betas or RCs for other versions.
        // A stable client's single-release endpoint must never return those.
        if !version.pre.is_empty()
            && (!candidate
                || !is_candidate(&version)
                || (version.major, version.minor, version.patch)
                    != (local.major, local.minor, local.patch))
        {
            if candidate && fallback == ResultKind::Failed {
                fallback = ResultKind::NoMatch;
            }
            continue;
        }
        if !version.cmp_precedence(&local).is_gt() {
            if fallback != ResultKind::Incomplete {
                fallback = ResultKind::Current;
            }
        } else if !has_installer(item, &version) {
            fallback = ResultKind::Incomplete;
        } else if best
            .as_ref()
            .is_none_or(|(v, _)| version.cmp_precedence(v).is_gt())
        {
            best = Some((version, tag));
        }
    }
    best.map_or(fallback, |(_, tag)| ResultKind::Available(tag.to_owned()))
}

#[cfg(target_os = "macos")]
async fn latest(proxy: Option<(std::ffi::CString, u16)>) -> ResultKind {
    use std::ffi::c_void;
    type Sender = async_channel::Sender<ResultKind>;
    unsafe extern "C" {
        fn nrr_latest_release(
            context: *mut c_void,
            release_candidate: bool,
            host: *const std::ffi::c_char,
            port: u16,
            complete: extern "C" fn(*mut c_void, isize, *const u8, usize),
        );
    }
    extern "C" fn complete(context: *mut c_void, status: isize, bytes: *const u8, len: usize) {
        // SAFETY: NSURLSession invokes the completion exactly once. Its NSData
        // is alive for this call and only an owned result crosses threads.
        let sender = unsafe { Box::from_raw(context.cast::<Sender>()) };
        let body = if bytes.is_null() || len > 2 * 1024 * 1024 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(bytes, len) }
        };
        let _ = sender.try_send(interpret(status, body, CURRENT));
    }
    let (sender, receiver) = async_channel::bounded::<ResultKind>(1);
    // SAFETY: complete takes ownership of this sender, even if the view closes.
    let candidate = Version::parse(CURRENT).is_ok_and(|v| is_candidate(&v));
    let (host, port) = proxy
        .as_ref()
        .map_or((std::ptr::null(), 0), |(h, p)| (h.as_ptr(), *p));
    unsafe {
        nrr_latest_release(
            Box::into_raw(Box::new(sender)).cast(),
            candidate,
            host,
            port,
            complete,
        )
    };
    receiver.recv().await.unwrap_or(ResultKind::Failed)
}

#[cfg(target_os = "linux")]
fn latest(proxy: Option<(std::ffi::CString, u16)>) -> ResultKind {
    // Diagnostic copies never use the network.
    #[cfg(feature = "diagnostics")]
    let answer = {
        let _ = proxy;
        let file = crate::test_dir().join("update-response.json");
        std::fs::read(file).ok().map(|body| (200, body))
    };
    #[cfg(not(feature = "diagnostics"))]
    let answer = {
        let candidate = Version::parse(CURRENT).is_ok_and(|v| is_candidate(&v));
        let page = if candidate { "?per_page=30" } else { "/latest" };
        let proxy = proxy
            .as_ref()
            .and_then(|(host, port)| Some((host.to_str().ok()?, *port)));
        linux::download(&format!("{FEED}{page}"), proxy)
    };
    answer.map_or(ResultKind::Failed, |(status, body)| {
        interpret(status, &body, CURRENT)
    })
}

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Checking {
        manual: bool,
    },
    Notice(ResultKind),
}

impl State {
    fn start(&mut self, manual: bool) -> bool {
        if let Self::Checking { manual: pending } = self {
            *pending |= manual;
            return false;
        }
        *self = Self::Checking { manual };
        true
    }

    fn finish(&mut self, result: ResultKind) {
        *self = if matches!(self, Self::Checking { manual: true })
            || matches!(result, ResultKind::Available(_))
        {
            Self::Notice(result)
        } else {
            Self::Idle
        };
    }
}

impl Pad {
    pub(super) fn start_update_check(&mut self, cx: &mut Context<Self>) {
        if !cfg!(feature = "diagnostics") || !std::env::args_os().any(|a| a == "--probe-quit") {
            self.check_updates(false, cx);
        }
    }

    pub(super) fn check_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if manual && self.loading() {
            self.status = "Wait for settings to load".into();
            cx.notify();
            return;
        }
        let start = self.updates.start(manual);
        if manual {
            cx.notify();
        }
        if start {
            let proxy = self
                .settings
                .extra
                .proxy_parts()
                .expect("validated proxy")
                .map(|(h, p)| (std::ffi::CString::new(h).unwrap(), p));
            cx.spawn(async move |view, cx| {
                #[cfg(not(target_os = "linux"))]
                let result = latest(proxy).await;
                #[cfg(target_os = "linux")]
                let result = cx.background_spawn(async move { latest(proxy) }).await;
                let _ = view.update(cx, |pad, cx| {
                    pad.updates.finish(result);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn update_banner(
        &self,
        colors: chrome::Colors,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let chrome::Colors {
            soft,
            line,
            ink,
            bg,
            ..
        } = colors;
        let turkish = self.settings.prefs.turkish;
        let tr = i18n::labels(turkish);
        let message = match &self.updates {
            State::Idle | State::Checking { manual: false } => return None,
            State::Checking { manual: true } => {
                format!("{}   ·   {CURRENT}", tr("Checking for updates…"))
            }
            State::Notice(ResultKind::Available(tag)) if turkish => format!(
                "NotepadRR {} çıktı. Yüklü sürüm {CURRENT}.",
                tag.trim_start_matches('v')
            ),
            State::Notice(ResultKind::Available(tag)) => format!(
                "NotepadRR {} is available. You have {CURRENT}.",
                tag.trim_start_matches('v')
            ),
            State::Notice(ResultKind::Current) if turkish => format!("NotepadRR {CURRENT} güncel."),
            State::Notice(ResultKind::Unpublished) if turkish => {
                format!("GitHub’da yayımlanmış sürüm bulunamadı. Yüklü sürüm {CURRENT}.")
            }
            State::Notice(ResultKind::Current) => format!("NotepadRR {CURRENT} is up to date."),
            State::Notice(ResultKind::Unpublished) => {
                format!("No public release found on GitHub. You have {CURRENT}.")
            }
            State::Notice(ResultKind::NoMatch) => {
                tr("No compatible release was found for this version.").to_owned()
            }
            State::Notice(ResultKind::Incomplete) => {
                tr("A newer release is missing its Mac installer or checksum. Try again later.")
                    .to_owned()
            }
            State::Notice(ResultKind::Failed) if self.settings.extra.proxy.is_some() => {
                tr("Update failed. Check Preferences → MISC. → Updater proxy.").to_owned()
            }
            State::Notice(ResultKind::Failed) => {
                tr("Couldn’t check for updates. Try again later.").to_owned()
            }
        };
        let button = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .flex_shrink_0()
                .cursor_pointer()
                .px_2()
                .py_1()
                .rounded_md()
                .hover(move |s| s.bg(rgb(line)))
                .child(tr(label))
        };
        let mut bar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .size(px(7.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(0xef762c)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::MEDIUM)
                    .child(message),
            );
        match &self.updates {
            State::Notice(ResultKind::Available(tag)) => {
                // Use the fixed project origin and the validated version only.
                let url = format!("{RELEASES}/tag/{tag}");
                bar = bar.child(
                    button("View Release")
                        .bg(rgb(ink))
                        .text_color(rgb(bg))
                        .hover(move |s| s.bg(rgb(ink)).opacity(0.85))
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                );
            }
            State::Notice(ResultKind::Failed | ResultKind::Incomplete) => {
                bar = bar.child(
                    button("Retry").on_click(cx.listener(|p, _, _, cx| p.check_updates(true, cx))),
                );
            }
            _ => {}
        }
        if matches!(
            self.updates,
            State::Notice(ResultKind::Unpublished | ResultKind::NoMatch | ResultKind::Failed)
        ) {
            bar = bar.child(button("Releases").on_click(|_, _, cx| cx.open_url(RELEASES)));
        }
        if matches!(self.updates, State::Notice(_)) {
            bar = bar.child(button("Dismiss").on_click(cx.listener(|p, _, _, cx| {
                p.updates = State::Idle;
                cx.notify();
            })));
        }
        Some(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::{CURRENT, INSTALLER, ResultKind, State, interpret};
    use ResultKind::*;

    #[test]
    #[ignore = "run scripts/test-updates.py with a notarized stable DMG"]
    fn controlled_release_feed() {
        let feed = std::env::var_os("NRR_TEST_RELEASE_FEED").expect("path to downloaded feed");
        let bytes = std::fs::read(feed).unwrap();
        let item: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let tag = item["tag_name"].as_str().unwrap();
        let version = tag.strip_prefix('v').unwrap();
        let mut state = State::default();
        for manual in [false, true] {
            assert!(state.start(manual));
            state.finish(interpret(200, &bytes, "0.0.0"));
            assert!(matches!(&state, State::Notice(Available(t)) if t == tag));
            assert!(state.start(manual));
            state.finish(interpret(200, &bytes, version));
            assert!(matches!(
                (manual, &state),
                (false, State::Idle) | (true, State::Notice(Current))
            ));
        }
        let mut missing = item.clone();
        missing["assets"].as_array_mut().unwrap().pop();
        let partial = serde_json::to_vec(&missing).unwrap();
        assert!(state.start(false));
        state.finish(interpret(200, &partial, "0.0.0"));
        assert!(matches!(state, State::Idle));
        assert!(state.start(true));
        state.finish(interpret(200, &partial, "0.0.0"));
        assert!(matches!(state, State::Notice(Incomplete)));
        assert!(state.start(true));
        state.finish(interpret(0, &[], "0.0.0"));
        assert!(matches!(state, State::Notice(Failed)));
        assert!(state.start(true));
        state.finish(interpret(200, &bytes, "0.0.0"));
        assert!(matches!(&state, State::Notice(Available(t)) if t == tag));
        let list = serde_json::to_vec(&[&item]).unwrap();
        assert_eq!(
            interpret(200, &list, &format!("{version}-rc.1")),
            Available(tag.into())
        );
    }

    #[test]
    fn incomplete_update_is_silent_and_can_be_retried() {
        let data = br#"{"tag_name":"v0.9.47","draft":false,"prerelease":false,"assets":[]}"#;
        let mut state = State::default();
        assert!(state.start(false));
        state.finish(interpret(200, data, "0.9.46"));
        assert!(matches!(state, State::Idle));
        assert!(state.start(true));
        state.finish(interpret(0, b"", "0.9.46"));
        assert!(matches!(state, State::Notice(Failed)));
        assert!(state.start(true));
        state.finish(release("v0.9.47", "0.9.46"));
        assert!(matches!(state, State::Notice(Available(_))));
    }

    fn fixture(tag: &str, pre: bool, draft: bool) -> serde_json::Value {
        let version = tag.strip_prefix('v').unwrap_or(tag);
        let dmg = format!("NotepadRR-{version}-68{INSTALLER}");
        serde_json::json!({"tag_name": tag, "prerelease": pre, "draft": draft, "assets":[
            {"name":dmg, "state":"uploaded","size":12345},
            {"name":format!("{dmg}.sha256"),"state":"uploaded","size":110}
        ]})
    }

    #[test]
    fn requires_uploaded_matching_image_and_checksum() {
        let item = fixture("v1.0.0", false, false);
        let check =
            |data: &serde_json::Value| interpret(200, &serde_json::to_vec(data).unwrap(), "0.9.46");
        assert_eq!(check(&item), Available("v1.0.0".into()));
        for (index, key, value) in [
            (0, "state", serde_json::json!("starter")),
            (1, "size", serde_json::json!(0)),
            (
                1,
                "name",
                serde_json::json!(format!("NotepadRR-1.0.0-69{INSTALLER}.sha256")),
            ),
        ] {
            let mut bad = item.clone();
            bad["assets"][index][key] = value;
            assert_eq!(check(&bad), Incomplete);
        }
        let (this, other) = if cfg!(target_arch = "x86_64") {
            ("x86_64", "arm64")
        } else {
            ("arm64", "x86_64")
        };
        let elsewhere = INSTALLER.replace(this, other);
        for wrong in [
            format!("1.0.1-68{INSTALLER}"),
            format!("1.0.0-68-{this}-local.dmg"),
            format!("1.0.0-68-{this}-signed.dmg"),
            format!("1.0.0-68{elsewhere}"),
            format!("1.0.0-x{INSTALLER}"),
        ] {
            let mut bad = item.clone();
            bad["assets"][0]["name"] = format!("NotepadRR-{wrong}").into();
            bad["assets"][1]["name"] = format!("NotepadRR-{wrong}.sha256").into();
            assert_eq!(check(&bad), Incomplete);
        }
        let mut missing = item;
        missing["assets"] = serde_json::json!([]);
        let rc = fixture("v1.0.0-rc.2", true, false);
        let list = serde_json::json!([missing, rc]);
        assert_eq!(
            interpret(200, &serde_json::to_vec(&list).unwrap(), "1.0.0-rc.1"),
            Available("v1.0.0-rc.2".into())
        );
    }

    fn release(tag: &str, installed: &str) -> ResultKind {
        let json = fixture(tag, false, false);
        let data = if super::is_candidate(&semver::Version::parse(installed).unwrap()) {
            serde_json::json!([json])
        } else {
            json
        };
        interpret(200, data.to_string().as_bytes(), installed)
    }

    #[test]
    fn compares_numeric_versions_and_ignores_build_metadata() {
        assert_eq!(release("v0.9.10", "0.9.9"), Available("v0.9.10".into()));
        assert_eq!(release("0.9.19", "0.9.11"), Available("0.9.19".into()));
        assert_eq!(release("v0.9.9", "0.9.11"), Current);
        assert_eq!(release("0.9.11+31", "0.9.11"), Current);
        assert_eq!(release("1.0.0", "1.0.0-rc.1"), Available("1.0.0".into()));
    }

    #[test]
    fn candidates_follow_their_own_series_and_stable_releases() {
        let check = |rows: &[(&str, bool, bool)]| {
            let list = rows
                .iter()
                .map(|(tag, pre, draft)| fixture(tag, *pre, *draft))
                .collect::<Vec<_>>();
            interpret(200, &serde_json::to_vec(&list).unwrap(), "1.0.0-rc.2")
        };
        let mut rows = vec![
            ("v1.0.0-rc.10", true, false),
            ("1.0.0-rc.3", true, false),
            ("v1.0.0-rc.11", true, true),
            ("v1.0.0-rc.12", false, false),
            ("1.0.0-rc.13.beta", true, false),
            ("1.1.0-rc.1", true, false),
            ("9.0.0/path", false, false),
            ("v0.9.23", false, false),
        ];
        assert_eq!(check(&rows), Available("v1.0.0-rc.10".into()));
        rows.push(("v1.0.0", false, false));
        assert_eq!(check(&rows), Available("v1.0.0".into()));
        assert_eq!(check(&[("1.0.0-rc.2", true, false)]), Current);
        assert_eq!(check(&[]), Unpublished);
        assert_eq!(interpret(200, b"[]", "0.9.23"), Failed);
        assert_eq!(interpret(200, b"{}", "1.0.0-rc.1"), Failed);
        assert_eq!(release("v1.0.0-rc.2", "0.9.23"), Failed);
    }

    #[test]
    fn unrelated_candidate_releases_are_not_transport_failures() {
        let unrelated = [
            fixture("v1.1.0-rc.3", true, false),
            fixture("v1.0.0-beta.2", true, false),
        ];
        let data = serde_json::to_vec(&unrelated).unwrap();
        let result = interpret(200, &data, "1.0.0-rc.1");
        assert_eq!(result, NoMatch);
        let mut state = State::default();
        assert!(state.start(false));
        state.finish(result);
        assert!(matches!(state, State::Idle));
        assert!(state.start(true));
        state.finish(interpret(200, &data, "1.0.0-rc.1"));
        assert!(matches!(state, State::Notice(NoMatch)));
        assert_eq!(interpret(200, br#"[{}]"#, "1.0.0-rc.1"), Failed);
    }

    #[test]
    fn rejects_drafts_previews_and_bad_responses() {
        for tag in ["v2.0.0-rc.1", "main", "1.0.0/path", "v2.0.0?next=1"] {
            assert_eq!(release(tag, CURRENT), Failed);
        }
        for body in [
            r#"{"tag_name":"v9.0.0","draft":true,"prerelease":false}"#,
            r#"{"tag_name":"v9.0.0","draft":false,"prerelease":true}"#,
            r#"{"tag_name":"v9.0.0"}"#,
            "not json",
        ] {
            assert_eq!(interpret(200, body.as_bytes(), CURRENT), Failed);
        }
        for status in [0, 403, 429, 500] {
            assert_eq!(interpret(status, b"", CURRENT), Failed);
        }
        assert_eq!(interpret(404, b"", CURRENT), Unpublished);
    }

    #[test]
    fn auto_only_announces_upgrades_and_manual_checks_share_the_request() {
        let mut state = State::default();
        for outcome in [Current, Unpublished, Failed, Incomplete, NoMatch] {
            assert!(state.start(false));
            state.finish(outcome);
            assert!(matches!(state, State::Idle));
        }
        assert!(state.start(false));
        state.finish(Available("v1.0.0".into()));
        assert!(matches!(state, State::Notice(Available(_))));
        assert!(state.start(false));
        assert!(!state.start(true));
        state.finish(Current);
        assert!(matches!(state, State::Notice(Current)));
        assert!(state.start(true));
        state.finish(Failed);
        assert!(matches!(state, State::Notice(Failed)));
    }
}
