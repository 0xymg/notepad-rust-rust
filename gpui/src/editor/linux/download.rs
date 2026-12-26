//! The update check, through a tool that every distribution has.
use super::programs::quiet;
use std::process::{Command, Output};

const AGENT: &str = "NotepadRR";
const ACCEPT: &str = "Accept: application/vnd.github+json";
const LIMIT: usize = 2 * 1024 * 1024;

fn curl(url: &str, proxy: Option<&str>) -> Command {
    let mut command = quiet("curl");
    // The first option keeps the user's own settings for curl out of this.
    command.args(["-q", "--silent", "--max-time", "15", "--proto", "=https"]);
    command.args(["--max-filesize", &LIMIT.to_string()]);
    command.args(["--user-agent", AGENT, "--header", ACCEPT]);
    command.args(["--write-out", "\n%{http_code}"]);
    if let Some(proxy) = proxy {
        command.args(["--proxy", proxy]);
    }
    command.args(["--", url]);
    command
}

fn curl_reply(output: Output) -> Option<(isize, Vec<u8>)> {
    let mut body = output.stdout;
    let end = body.iter().rposition(|b| *b == b'\n')?;
    let status = std::str::from_utf8(&body[end + 1..]).ok()?.parse().ok()?;
    body.truncate(end);
    (output.status.success() && body.len() <= LIMIT).then_some((status, body))
}

fn wget(url: &str, proxy: Option<&str>) -> Command {
    let mut command = quiet("wget");
    command.args(["--no-config", "--server-response", "--output-document=-"]);
    command.args(["--timeout=15", "--tries=1", "--max-redirect=0"]);
    command.args(["--user-agent", AGENT, "--header", ACCEPT]);
    if let Some(proxy) = proxy {
        command.args(["-e", "use_proxy=yes", "-e", &format!("https_proxy={proxy}")]);
    }
    command.args(["--", url]);
    command
}

fn wget_reply(output: Output) -> Option<(isize, Vec<u8>)> {
    // The status line of the last answer: "  HTTP/1.1 200 OK".
    let log = String::from_utf8_lossy(&output.stderr);
    let status = log
        .lines()
        .filter_map(|line| line.trim().strip_prefix("HTTP/")?.split(' ').nth(1))
        .next_back()?
        .parse()
        .ok()?;
    (output.stdout.len() <= LIMIT).then_some((status, output.stdout))
}

/// The answer of the server and its status, from the tool that is there.
pub(in crate::editor) fn download(
    url: &str,
    proxy: Option<(&str, u16)>,
) -> Option<(isize, Vec<u8>)> {
    let proxy = proxy.map(|(host, port)| format!("http://{host}:{port}"));
    let run = |mut command: Command| command.output();
    match run(curl(url, proxy.as_deref())) {
        Ok(output) => curl_reply(output),
        Err(_) => wget_reply(run(wget(url, proxy.as_deref())).ok()?),
    }
}

#[cfg(test)]
mod tests {
    use super::{curl_reply, wget_reply};
    use std::{os::unix::process::ExitStatusExt, process::Output};

    fn output(code: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    #[test]
    fn answers_of_both_tools_are_understood() {
        let curl = |code, text| curl_reply(output(code, text, ""));
        assert_eq!(curl(0, "[\n]\n200"), Some((200, b"[\n]".to_vec())));
        assert_eq!(curl(0, "\n404"), Some((404, vec![])));
        assert_eq!(curl(6, "\n000"), None);
        let log = "  HTTP/1.1 301 Moved\n  Server: a\n  HTTP/2 200 \n  a: HTTP/9 9\n";
        assert_eq!(
            wget_reply(output(0, "[]", log)),
            Some((200, b"[]".to_vec()))
        );
        assert_eq!(wget_reply(output(4, "", "no address")), None);
    }
}
