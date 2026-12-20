//! One background check per launch, shared with the manual menu command.
use super::*;
use semver::Version;
use serde_json::Value;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/0xymg/notepadrr/releases";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ResultKind {
    Available(String),
    Current,
    Unpublished,
    Failed,
}

fn is_candidate(version: &Version) -> bool {
    version.pre.as_str().strip_prefix("rc.").is_some_and(|n| {
        !n.starts_with('0') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
    })
}

fn eligible<'a>(item: &'a Value, local: &Version) -> Option<(Version, &'a str)> {
    if item["draft"] != false {
        return None;
    }
    let tag = item["tag_name"].as_str()?;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    // Only RC builds follow prereleases, and only for their own release line.
    let allowed = if version.pre.is_empty() {
        item["prerelease"] == false
    } else {
        item["prerelease"] == true
            && is_candidate(local)
            && is_candidate(&version)
            && (version.major, version.minor, version.patch)
                == (local.major, local.minor, local.patch)
    };
    allowed.then_some((version, tag))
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
    let best = if is_candidate(&local) {
        let Some(list) = data.as_array() else {
            return ResultKind::Failed;
        };
        if list.is_empty() {
            return ResultKind::Unpublished;
        }
        list.iter()
            .filter_map(|release| eligible(release, &local))
            .max_by(|a, b| a.0.cmp_precedence(&b.0))
    } else {
        eligible(&data, &local)
    };
    match best {
        Some((version, tag)) if version.cmp_precedence(&local).is_gt() => {
            ResultKind::Available(tag.to_owned())
        }
        Some(_) => ResultKind::Current,
        None => ResultKind::Failed,
    }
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

#[cfg(not(target_os = "macos"))]
async fn latest(proxy: Option<(std::ffi::CString, u16)>) -> ResultKind {
    ResultKind::Failed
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
                let result = latest(proxy).await;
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
            State::Notice(ResultKind::Failed) => {
                bar = bar.child(
                    button("Retry").on_click(cx.listener(|p, _, _, cx| p.check_updates(true, cx))),
                );
            }
            _ => {}
        }
        if matches!(
            self.updates,
            State::Notice(ResultKind::Unpublished | ResultKind::Failed)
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
    use super::{CURRENT, ResultKind, State, interpret};
    use ResultKind::*;

    fn release(tag: &str, installed: &str) -> ResultKind {
        let json = serde_json::json!({"tag_name": tag, "prerelease": false, "draft": false, "html_url": "https://example.com"});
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
            let list=rows.iter().map(|(tag,pre,draft)|serde_json::json!({"tag_name":tag,"prerelease":pre,"draft":draft})).collect::<Vec<_>>();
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
        for outcome in [Current, Unpublished, Failed] {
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
