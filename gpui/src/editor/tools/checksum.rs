//! Text is UTF-8. Files are read as bytes, including any BOM and original line endings.
use sha2::Digest;
use std::{
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::editor) enum Algorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
}

impl Algorithm {
    pub(super) const ALL: [Self; 4] = [Self::Md5, Self::Sha1, Self::Sha256, Self::Sha512];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA-1",
            Self::Sha256 => "SHA-256",
            Self::Sha512 => "SHA-512",
        }
    }
    fn hash(self, read: impl Read, cancel: &AtomicBool) -> io::Result<String> {
        match self {
            Self::Md5 => stream::<md5::Md5>(read, cancel),
            Self::Sha1 => stream::<sha1::Sha1>(read, cancel),
            Self::Sha256 => stream::<sha2::Sha256>(read, cancel),
            Self::Sha512 => stream::<sha2::Sha512>(read, cancel),
        }
    }

    pub(super) fn text(self, text: &str, lines: bool) -> Result<String, &'static str> {
        let digest = |s: &str| match self {
            Self::Md5 => format!("{:x}", md5::Md5::digest(s.as_bytes())),
            Self::Sha1 => format!("{:x}", sha1::Sha1::digest(s.as_bytes())),
            Self::Sha256 => format!("{:x}", sha2::Sha256::digest(s.as_bytes())),
            Self::Sha512 => format!("{:x}", sha2::Sha512::digest(s.as_bytes())),
        };
        if !lines {
            return Ok(digest(text));
        }
        let mut out = String::new();
        for (i, line) in text.lines().enumerate() {
            if i >= 10000 {
                return Err("Select at most 10,000 lines.");
            }
            if i > 0 {
                out.push('\n')
            }
            out.push_str(&digest(line));
        }
        Ok(out)
    }

    pub(super) fn file(self, path: &Path, cancel: &AtomicBool) -> io::Result<String> {
        if !path.metadata()?.is_file() {
            return Err(io::Error::other("Not a regular file"));
        }
        let mut opts = std::fs::File::options();
        opts.read(true);
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // O_NONBLOCK prevents waiting on a FIFO swapped in after metadata().
            opts.custom_flags(libc::O_NONBLOCK);
        }
        let file = opts.open(path)?;
        let before = file.metadata()?;
        if !before.is_file() {
            return Err(io::Error::other("Not a regular file"));
        }
        let sum = self.hash(&file, cancel)?;
        let after = file.metadata()?;
        if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
            return Err(io::Error::other("File changed during read"));
        }
        Ok(sum)
    }
}

fn stream<D: Digest>(mut read: impl Read, cancel: &AtomicBool) -> io::Result<String> {
    use std::fmt::Write;
    let mut state = D::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match read.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => state.update(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    let mut out = String::new();
    for b in state.finalize() {
        write!(out, "{b:02x}").unwrap()
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Algorithm::*, *};
    #[test]
    fn known_answers() {
        for (algo, sum) in [
            (Md5, "900150983cd24fb0d6963f7d28e17f72"),
            (Sha1, "a9993e364706816aba3e25717850c26c9cd0d89d"),
            (
                Sha256,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                Sha512,
                concat!(
                    "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a",
                    "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
                ),
            ),
        ] {
            assert_eq!(algo.text("abc", false).unwrap(), sum);
        }
    }

    #[test]
    fn lines_keep_internal_blanks_and_unicode() {
        let text = "çığ\r\n\r\nabc\n";
        let expected = ["çığ", "", "abc"]
            .map(|s| Sha256.text(s, false).unwrap())
            .join("\n");
        assert_eq!(Sha256.text(text, true).unwrap(), expected);
        assert_ne!(
            Sha256.text(text, false).unwrap(),
            Sha256.text(&text.replace('\r', ""), false).unwrap()
        );
        assert_eq!(
            Md5.text("", false).unwrap(),
            "d41d8cd98f00b204e9800998ecf8427e"
        );
    }

    #[test]
    fn actual_file_matches_text_bytes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/editor/tools/checksum.rs");
        for algo in Algorithm::ALL {
            assert_eq!(
                algo.file(&path, &AtomicBool::new(false)).unwrap(),
                algo.text(include_str!("checksum.rs"), false).unwrap()
            );
        }
    }

    #[test]
    fn binary_and_cancellation() {
        let bytes = [0xff, 0, 10, 13].repeat(50000);
        let token = AtomicBool::new(false);
        let hash = Sha256.hash(&bytes[..], &token).unwrap();
        assert_eq!(hash, format!("{:x}", sha2::Sha256::digest(&bytes)));
        token.store(true, Ordering::Relaxed);
        assert_eq!(
            Md5.hash(&bytes[..], &token).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert!(Sha1.file(Path::new("."), &token).is_err());
    }
}
