//! Terminal requests are handed to the running app through Launch Services.
//! The URL contains only a temporary basename. Never accept paths or text in it.
//! On Linux they go to the app through its socket, see [`crate::linux::instance`].
use crate::paths::{self, home};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const LIMIT: usize = 8 * 1024 * 1024;
const PREFIX: &str = "request-";
const TIMEOUT: Duration = Duration::from_secs(20);
pub const HELP: &str = "Usage: nrr                        Open or activate NotepadRR
       nrr .                      Open the current folder as a workspace
       nrr [--new-window] [--] FILE... | DIRECTORY...
       nrr [-n] --goto LINE[:COLUMN] FILE
       nrr [-n] --log FILE
       nrr [-n] --session SESSION.nrrsession
       nrr [-n] -                 Read UTF-8 from stdin into a new tab
       nrr --install              Link nrr into ~/.local/bin
       nrr --help | --version

-n, --new-window  Open in another editor window
-g, --goto        One-based line and column
Use -- before filenames beginning with a dash.";

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    pub new_window: bool,
    pub items: Vec<Item>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    File(PathBuf, Option<(u32, u32)>),
    Folder(PathBuf),
    Log(PathBuf),
    Session(PathBuf),
    Text(String),
}

fn position(s: &str) -> Result<(u32, u32), String> {
    let (line, col) = s.split_once(':').unwrap_or((s, "1"));
    let number = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|x| *x > 0)
            .ok_or("Expected LINE[:COLUMN] starting at 1")
    };
    Ok((number(line)?, number(col)?))
}

fn parse(args: Vec<String>, stdin: impl Read) -> Result<Launch, String> {
    let mut launch = Launch {
        new_window: false,
        items: vec![],
    };
    let mut args = args.into_iter();
    let mut options = true;
    let mut goto = None;
    let mut log = false;
    let mut session = false;
    let mut stdin = Some(stdin);
    while let Some(arg) = args.next() {
        if options {
            match arg.as_str() {
                "--" => {
                    options = false;
                    continue;
                }
                "--new-window" | "-n" => {
                    launch.new_window = true;
                    continue;
                }
                "--goto" | "-g" if goto.is_none() => {
                    goto = Some(position(&args.next().ok_or("Missing line number")?)?);
                    continue;
                }
                "--session" if !session => {
                    session = true;
                    continue;
                }
                "--log" if !log => {
                    log = true;
                    continue;
                }
                "-" => {
                    let mut text = String::new();
                    stdin
                        .take()
                        .ok_or("Only one stdin argument is allowed")?
                        .take(LIMIT as u64 + 1)
                        .read_to_string(&mut text)
                        .map_err(|_| "Expected UTF-8 on stdin")?;
                    if text.len() > LIMIT || text.contains('\0') {
                        return Err("Expected up to 8 MiB of text without NUL".into());
                    }
                    launch.items.push(Item::Text(text));
                    continue;
                }
                s if s.starts_with('-') => {
                    return Err(format!("Unknown or repeated option {s}. Try nrr --help."));
                }
                _ => {}
            }
        }
        let path = fs::canonicalize(&arg).map_err(|e| format!("{arg}: {e}"))?;
        launch.items.push(if path.is_dir() {
            Item::Folder(path)
        } else if path.is_file() {
            Item::File(path, None)
        } else {
            return Err(format!("{arg}: expected a regular file or directory"));
        });
    }
    let modes = usize::from(goto.is_some()) + usize::from(session) + usize::from(log);
    if modes > 0 {
        if modes != 1 {
            return Err("Choose one of --goto, --log or --session".into());
        }
        let [Item::File(path, _)] = launch.items.as_slice() else {
            return Err("This option requires exactly one file".into());
        };
        let path = path.clone();
        if session {
            crate::recovery::portable::SessionFile::read(&path)?;
        }
        launch.items[0] = if log {
            Item::Log(path)
        } else if session {
            Item::Session(path)
        } else {
            Item::File(path, goto)
        };
    }
    if launch.items.len() > 256 {
        return Err("Open at most 256 items at a time".into());
    }
    Ok(launch)
}

impl Launch {
    pub(crate) fn is_valid(&self) -> bool {
        self.items.len() <= 256
            && self.items.iter().all(|item| match item {
                Item::Text(s) => s.len() <= LIMIT && !s.contains('\0'),
                Item::File(_, Some((0, _) | (_, 0))) => false,
                Item::File(p, _) | Item::Session(p) | Item::Log(p) | Item::Folder(p) => {
                    p.is_absolute()
                }
            })
    }
}

fn inbox() -> io::Result<PathBuf> {
    Ok(paths::data()?.join("cli"))
}
#[cfg(any(target_os = "macos", test))]
fn stage(dir: &Path, request: &Launch) -> io::Result<tempfile::NamedTempFile> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other("Expected a private CLI directory"));
    }
    let mut file = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(24)
        .tempfile_in(dir)?;
    {
        let mut writer = io::BufWriter::new(&mut file);
        serde_json::to_writer(&mut writer, request)?;
        io::Write::flush(&mut writer)?;
    }
    if file.as_file().metadata()?.len() > 64 * 1024 * 1024 {
        return Err(io::Error::other("Request too large"));
    }
    Ok(file)
}

pub fn valid_id(id: &str) -> bool {
    id.strip_prefix(PREFIX)
        .is_some_and(|s| s.len() == 24 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
}
fn take(dir: &Path, id: &str) -> io::Result<Launch> {
    let invalid = || io::Error::other("Invalid CLI request");
    if !valid_id(id) {
        return Err(invalid());
    }
    let path = dir.join(id);
    let mut file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(&path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.mode() & 0o077 != 0
        || meta.nlink() != 1
        || meta.len() > 64 * 1024 * 1024
        || meta.modified()?.elapsed().unwrap_or_default() > TIMEOUT
    {
        return Err(invalid());
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    (&mut file).take(meta.len()).read_to_end(&mut data)?;
    let launch: Launch = serde_json::from_slice(&data)?;
    if !launch.is_valid() {
        return Err(invalid());
    }
    fs::remove_file(path)?;
    Ok(launch)
}

pub fn receive(id: &str) -> io::Result<Launch> {
    take(&inbox()?, id)
}

fn link(exe: &Path, dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join("nrr");
    if fs::read_link(&path).ok().as_deref() != Some(exe) {
        std::os::unix::fs::symlink(exe, &path)?;
    }
    Ok(path)
}

// An AppImage runs from a folder that disappears with it. The variables may
// come from another AppImage that started us, such as a terminal.
#[cfg(target_os = "linux")]
fn image() -> Option<PathBuf> {
    let [folder, image] = ["APPDIR", "APPIMAGE"].map(|name| env::var_os(name).map(PathBuf::from));
    let folder = folder?.canonicalize().ok()?;
    let exe = env::current_exe().ok()?.canonicalize().ok()?;
    image.filter(|p| exe.starts_with(folder) && p.is_absolute() && p.is_file())
}

#[cfg(target_os = "linux")]
fn executable() -> io::Result<PathBuf> {
    match image() {
        Some(image) => Ok(image),
        None => env::current_exe()?.canonicalize(),
    }
}

/// The name of the command the user typed. An AppImage calls its contents by another one.
#[cfg(target_os = "linux")]
pub fn called(first: Option<std::ffi::OsString>) -> Option<std::ffi::OsString> {
    image().and_then(|_| env::var_os("ARGV0")).or(first)
}

#[cfg(target_os = "linux")]
pub fn install() -> io::Result<PathBuf> {
    link(&executable()?, &home()?.join(".local/bin"))
}

#[cfg(not(target_os = "linux"))]
pub fn install() -> io::Result<PathBuf> {
    let exe = env::current_exe()?.canonicalize()?;
    if exe
        .ancestors()
        .nth(3)
        .is_none_or(|p| p.extension().is_none_or(|e| e != "app"))
        || exe.starts_with("/Volumes")
    {
        return Err(io::Error::other(
            "Move NotepadRR.app to Applications before installing nrr.",
        ));
    }
    link(&exe, &home()?.join(".local/bin"))
}

/// Run once per user, only for installed copies. A user who removes the
/// symlink can still opt back in with Settings or --install.
pub fn install_on_first_launch() -> io::Result<()> {
    let exe = env::current_exe()?.canonicalize()?;
    let path = env::var_os("PATH").unwrap_or_default();
    // Finder's PATH may omit Homebrew.
    let extra = ["/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    setup_link(&exe, &home()?, env::split_paths(&path).chain(extra))
}

fn setup_link(exe: &Path, home: &Path, path: impl Iterator<Item = PathBuf>) -> io::Result<()> {
    let bundle = "Applications/NotepadRR.app/Contents/MacOS/NotepadRR";
    if exe != Path::new("/").join(bundle) && exe != home.join(bundle) {
        return Ok(());
    }
    let support = paths::data_in(home);
    let marker = support.join("cli-setup-v1");
    if marker.try_exists()? {
        return Ok(());
    }
    let bin = home.join(".local/bin");
    let mut occupied = false;
    for dir in std::iter::once(bin.clone())
        .chain(path)
        .filter(|p| p.is_absolute())
    {
        match dir.join("nrr").symlink_metadata() {
            Ok(_) => {
                occupied = true;
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&support)?;
    if !occupied {
        link(exe, &bin)?;
    }
    match File::create_new(marker) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn run(args: Vec<String>, version: &str) -> Result<(), String> {
    if args == ["--version"] || args == ["-V"] {
        println!("NotepadRR {version}");
        return Ok(());
    }
    if args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return Ok(());
    }
    if args == ["--install"] {
        let path = install().map_err(|e| e.to_string())?;
        println!(
            "Installed {}. Include ~/.local/bin in PATH.",
            path.display()
        );
        return Ok(());
    }
    let launch = parse(args, io::stdin().lock())?;
    dispatch(launch).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn dispatch(launch: Launch) -> io::Result<()> {
    use crate::linux::instance::{Message, is_running, offer};
    use std::{os::unix::process::CommandExt, process::Stdio};
    let dir = paths::data()?;
    let bare = launch.items.is_empty() && !launch.new_window;
    let message = Message::new((!bare).then_some(launch));
    if offer(&dir, &message)? {
        return Ok(());
    }
    let mut command = Command::new(executable()?);
    command
        .current_dir(home()?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // The app outlives this terminal.
    // SAFETY: setsid is safe between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    let mut app = command.spawn()?;
    let start = Instant::now();
    while !(if bare {
        is_running(&dir)
    } else {
        offer(&dir, &message)?
    }) {
        // It leaves without an error when another start was faster.
        if app.try_wait()?.is_some_and(|status| !status.success()) {
            return Err(io::Error::other(
                "NotepadRR could not start. Run notepadrr in this terminal to see why.",
            ));
        }
        if start.elapsed() > TIMEOUT {
            return Err(io::Error::other("NotepadRR did not start in time"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn dispatch(launch: Launch) -> io::Result<()> {
    let exe = env::current_exe()?.canonicalize()?;
    let app = exe
        .ancestors()
        .nth(3)
        .filter(|p| p.extension().is_some_and(|x| x == "app"))
        .ok_or_else(|| io::Error::other("Use the nrr command from NotepadRR.app"))?;
    let mut command = Command::new("/usr/bin/open");
    command.arg("-a").arg(app);
    let pending = if launch.items.is_empty() && !launch.new_window {
        None
    } else {
        let request = stage(&inbox()?, &launch)?;
        command.arg(format!(
            "nrr-open://cli/{}",
            request.path().file_name().unwrap().to_string_lossy()
        ));
        Some(request)
    };
    if !command.status()?.success() {
        return Err(io::Error::other("Could not launch NotepadRR"));
    }
    if let Some(request) = pending {
        let start = Instant::now();
        while request.path().try_exists()? {
            if start.elapsed() > TIMEOUT {
                return Err(io::Error::other(
                    "NotepadRR did not receive the request. Check the running version.",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_and_dot_are_distinct_requests() {
        let bare = parse(vec![], io::empty()).unwrap();
        assert!(!bare.new_window && bare.items.is_empty());
        let dot = parse(vec![".".into()], io::empty()).unwrap();
        assert!(!dot.new_window);
        assert_eq!(dot.items, [Item::Folder(fs::canonicalize(".").unwrap())]);
    }

    #[test]
    fn first_launch_only_installs_from_applications_and_respects_removal() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let exe = home.join("Applications/NotepadRR.app/Contents/MacOS/NotepadRR");
        let cmd = home.join(".local/bin/nrr");
        let setup = |p: &Path| setup_link(p, home, std::iter::empty()).unwrap();
        setup(Path::new(
            "/Volumes/NotepadRR/NotepadRR.app/Contents/MacOS/NotepadRR",
        ));
        setup(&home.join("Downloads/NotepadRR.app/Contents/MacOS/NotepadRR"));
        assert!(!cmd.is_symlink());
        setup(&exe);
        assert_eq!(fs::read_link(&cmd).unwrap(), exe);
        fs::remove_file(&cmd).unwrap();
        setup(&exe);
        assert!(!cmd.is_symlink());
    }

    #[test]
    fn first_launch_never_shadows_an_existing_command() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let exe = Path::new("/Applications/NotepadRR.app/Contents/MacOS/NotepadRR");
        fs::write(home.join("nrr"), "existing").unwrap();
        setup_link(exe, home, [home.to_owned()].into_iter()).unwrap();
        assert!(!home.join(".local/bin/nrr").is_symlink());
        assert_eq!(fs::read_to_string(home.join("nrr")).unwrap(), "existing");
    }
    #[test]
    fn cli_modes_and_paths() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("İzmir #%20.txt");
        fs::write(&file, "abc").unwrap();
        let name = file.to_str().unwrap();
        let parse_args =
            |args: Vec<&str>| parse(args.into_iter().map(str::to_owned).collect(), &b"hello"[..]);
        let launch = parse_args(vec!["-n", "-g", "12:5", name]).unwrap();
        assert!(launch.new_window);
        assert_eq!(
            launch.items,
            [Item::File(file.canonicalize().unwrap(), Some((12, 5)))]
        );
        assert!(matches!(
            parse_args(vec!["--log", name]).unwrap().items[0],
            Item::Log(_)
        ));
        assert_eq!(
            parse_args(vec!["-"]).unwrap().items,
            [Item::Text("hello".into())]
        );
        assert_eq!(
            parse_args(vec![d.path().to_str().unwrap(), name])
                .unwrap()
                .items
                .len(),
            2
        );
        for bad in [
            vec!["-g", "0", name],
            vec!["-g", "1:0", name],
            vec!["--session", name],
            vec!["--log", "-"],
            vec!["--log", name, name],
            vec!["-", "-"],
            vec!["--foo"],
        ] {
            assert!(parse_args(bad).is_err());
        }
    }
    #[test]
    fn private_handoff_is_one_use_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("cli");
        let req = Launch {
            new_window: false,
            items: vec![Item::Text("😀\n".into())],
        };
        let file = stage(&inbox, &req).unwrap();
        let id = file.path().file_name().unwrap().to_str().unwrap();
        assert!(valid_id(id));
        assert_eq!(take(&inbox, id).unwrap(), req);
        assert!(take(&inbox, id).is_err());
        assert!(take(&inbox, "../unsafe").is_err());
        drop(stage(&inbox, &req).unwrap());
        assert_eq!(fs::read_dir(inbox).unwrap().count(), 0);
    }
    #[test]
    fn install_is_idempotent_and_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("NotepadRR");
        let path = link(&exe, dir.path()).unwrap();
        assert_eq!(link(&exe, dir.path()).unwrap(), path);
        fs::remove_file(&path).unwrap();
        fs::write(&path, "keep").unwrap();
        assert!(link(&exe, dir.path()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "keep");
    }
}
