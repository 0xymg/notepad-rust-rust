//! One running editor for each data folder. Later starts hand their files to it.
//!
//! The first process holds a lock and listens on a socket beside it, both in the
//! private data folder, so only the same user can reach them.
use crate::cli::Launch;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LOCK: &str = "instance.lock";
const SOCKET: &str = "instance.sock";
const TIMEOUT: Duration = Duration::from_secs(20);
const LIMIT: u64 = 64 * 1024 * 1024;

/// What a later start asks for.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Without one, only show the window.
    pub launch: Option<Launch>,
    /// Lets the window come to the front when the desktop guards the focus.
    pub token: Option<String>,
}

impl Message {
    pub fn new(launch: Option<Launch>) -> Self {
        let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty() && value.len() < 4096);
        Self { launch, token }
    }
}

/// A message whose sender still waits for an answer.
#[derive(Debug)]
pub struct Delivery {
    message: Message,
    sender: UnixStream,
}

impl PartialEq for Delivery {
    fn eq(&self, other: &Self) -> bool {
        self.message == other.message
    }
}
impl Eq for Delivery {}

impl Delivery {
    /// Tell the sender that the request is in good hands.
    pub fn accept(mut self) -> Message {
        let _ = self.sender.write_all(b"1");
        self.message
    }
}

pub struct Instance {
    _lock: File,
    socket: UnixListener,
}

// The address of a socket holds 108 bytes. A path through the open folder always fits.
fn address(dir: &Path) -> io::Result<(File, PathBuf)> {
    let folder = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
        .open(dir)?;
    let short = PathBuf::from(format!("/proc/self/fd/{}", folder.as_raw_fd()));
    let base = if short.is_dir() { &short } else { dir };
    Ok((folder, base.join(SOCKET)))
}

impl Instance {
    /// Become the running editor, or learn that there is one.
    pub fn claim(dir: &Path) -> io::Result<Option<Self>> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        if !dir.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("Expected a private profile directory"));
        }
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        let lock = File::options()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(dir.join(LOCK))?;
        match lock.try_lock() {
            Err(TryLockError::WouldBlock) => return Ok(None),
            result => result?,
        }
        // The lock proves that a socket found here is a leftover.
        match fs::remove_file(dir.join(SOCKET)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let (_folder, path) = address(dir)?;
        Ok(Some(Self {
            _lock: lock,
            socket: UnixListener::bind(path)?,
        }))
    }

    /// Wait for the next request.
    pub fn next(&self) -> io::Result<Delivery> {
        let (sender, _) = self.socket.accept()?;
        // A sender that stops halfway must not hold up the next one for long.
        sender.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut data = Vec::new();
        (&sender).take(LIMIT + 1).read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            return Err(io::Error::other("Request too large"));
        }
        let message: Message = serde_json::from_slice(&data)?;
        if !message.launch.as_ref().is_none_or(Launch::is_valid) {
            return Err(io::Error::other("Invalid request"));
        }
        Ok(Delivery { message, sender })
    }
}

/// Pass a request to the running editor. False when none is there to take it.
pub fn offer(dir: &Path, message: &Message) -> io::Result<bool> {
    let gone = |e: &io::Error| {
        use io::ErrorKind::*;
        matches!(
            e.kind(),
            NotFound | ConnectionRefused | ConnectionReset | BrokenPipe | UnexpectedEof
        )
    };
    let send = || {
        let (folder, path) = address(dir)?;
        // Another user could offer a folder with a socket of their own.
        // SAFETY: the call has no preconditions.
        if folder.metadata()?.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::other("The data folder belongs to another user"));
        }
        let mut stream = UnixStream::connect(path)?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        {
            let mut writer = io::BufWriter::new(&mut stream);
            serde_json::to_writer(&mut writer, message)?;
            writer.flush()?;
        }
        stream.shutdown(std::net::Shutdown::Write)?;
        stream.read_exact(&mut [0])
    };
    match send() {
        Ok(()) => Ok(true),
        Err(e) if gone(&e) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Err(io::Error::other(
            "NotepadRR did not receive the request. Check the running version.",
        )),
        Err(e) => Err(e),
    }
}

/// Whether an editor holds the folder. It may not listen yet.
pub fn is_running(dir: &Path) -> bool {
    File::open(dir.join(LOCK))
        .is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

/// Become the running editor or hand the request to it. None after the latter.
pub fn start(dir: &Path, message: &Message) -> io::Result<Option<Instance>> {
    let begin = Instant::now();
    loop {
        if let Some(instance) = Instance::claim(dir)? {
            return Ok(Some(instance));
        }
        if offer(dir, message)? {
            return Ok(None);
        }
        // It is about to listen or to leave.
        if begin.elapsed() > TIMEOUT {
            return Err(io::Error::other("The running NotepadRR does not answer"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Item;

    fn message(text: &str) -> Message {
        Message {
            launch: Some(Launch {
                new_window: true,
                items: vec![Item::Text(text.into())],
            }),
            token: Some("token".into()),
        }
    }

    #[test]
    fn later_starts_reach_the_first_even_below_a_long_path() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("a".repeat(120)).join("data");
        assert!(!offer(&dir, &message("nobody")).unwrap() && !is_running(&dir));
        let first = Instance::claim(&dir).unwrap().unwrap();
        assert!(Instance::claim(&dir).unwrap().is_none() && is_running(&dir));
        std::thread::scope(|s| {
            let sent = s.spawn(|| start(&dir, &message("😀\n")).unwrap().is_none());
            let request = first.next().unwrap();
            assert!(!sent.is_finished());
            assert_eq!(request.accept(), message("😀\n"));
            assert!(sent.join().unwrap());
            // A request that nobody took goes back to its sender.
            let sent = s.spawn(|| offer(&dir, &message("lost")).unwrap());
            drop(first.next().unwrap());
            assert!(!sent.join().unwrap());
        });
        // A crash leaves the socket behind.
        drop(first);
        assert!(dir.join(SOCKET).exists());
        assert!(!offer(&dir, &message("nobody")).unwrap() && !is_running(&dir));
        assert!(start(&dir, &message("first")).unwrap().is_some());
        assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
    }

    #[test]
    fn invalid_requests_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let first = Instance::claim(dir.path()).unwrap().unwrap();
        for bad in [
            "",
            "{",
            r#"{"launch":{"new_window":false,"items":[{"File":["a.txt",null]}]},"token":null}"#,
        ] {
            let (_folder, path) = address(dir.path()).unwrap();
            let mut stream = UnixStream::connect(path).unwrap();
            stream.write_all(bad.as_bytes()).unwrap();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            assert!(first.next().is_err());
            assert_eq!(stream.read(&mut [0]).unwrap(), 0);
        }
    }
}
