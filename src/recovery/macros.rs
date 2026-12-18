//! User-saved text edits, separate from automatic recovery and never executed at load.
use super::*;
use std::io::Read;

const FILE: &str = "macros-v1.json";
const MAX_FILE: u64 = 8 * 1024 * 1024;
pub const MAX_INSERT: usize = 1024 * 1024;
pub const MAX_STEPS: usize = 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Step {
    pub skip: isize,
    pub remove: usize,
    pub insert: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    pub steps: Vec<Step>,
}

pub enum Action {
    List,
    Save(Saved),
    Delete(String),
}

fn validate(entries: &[Saved]) -> io::Result<()> {
    if entries.len() > 64 {
        return Err(io::Error::other("Up to 64 macros can be saved"));
    }
    for (i, item) in entries.iter().enumerate() {
        let name = &item.name;
        if name.trim() != name
            || name.is_empty()
            || name.chars().count() > 64
            || name.chars().any(char::is_control)
        {
            return Err(io::Error::other("Use a name with 1–64 visible characters"));
        }
        if entries[..i]
            .iter()
            .any(|e| e.name.to_lowercase() == name.to_lowercase())
        {
            return Err(io::Error::other("That name is already in use"));
        }
        if item.steps.is_empty()
            || item.steps.len() > MAX_STEPS
            || item
                .steps
                .iter()
                .any(|s| s.remove > MAX_INSERT || s.insert.contains('\0'))
            || item.steps.iter().map(|s| s.insert.len()).sum::<usize>() > MAX_INSERT
        {
            return Err(io::Error::other("Invalid or oversized macro"));
        }
    }
    Ok(())
}

impl Store {
    pub fn macros(&self, action: Action) -> io::Result<Vec<Saved>> {
        let _lock = self
            .macro_lock
            .lock()
            .map_err(|_| io::Error::other("Macro store unavailable"))?;
        let path = self.dir.join(FILE);
        let mut entries: Vec<Saved> = match File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
        {
            Ok(file) => {
                if !file.metadata()?.is_file() {
                    return Err(io::Error::other("Invalid macro file"));
                }
                let mut data = vec![];
                file.take(MAX_FILE + 1).read_to_end(&mut data)?;
                if data.len() as u64 > MAX_FILE {
                    return Err(io::Error::other("Macro file too large"));
                }
                serde_json::from_slice(&data)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        validate(&entries)?;
        match action {
            Action::List => return Ok(entries),
            Action::Save(item) => entries.push(item),
            Action::Delete(name) => entries.retain(|entry| entry.name != name),
        }
        validate(&entries)?;
        let data = serde_json::to_vec(&entries)?;
        if data.len() as u64 > MAX_FILE {
            return Err(io::Error::other("Saved macros exceed 8 MiB"));
        }
        let mut tmp = NamedTempFile::new_in(&self.dir)?;
        tmp.write_all(&data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        File::open(&self.dir)?.sync_all()?;
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Saved {
        Saved {
            name: "Başlık".into(),
            steps: vec![Step {
                skip: -1,
                remove: 1,
                insert: "日本語🦀\n".into(),
            }],
        }
    }
    #[test]
    fn named_recordings_survive_relaunch_and_recovery_toggle() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap().store;
        let item = sample();
        store.macros(Action::Save(item.clone())).unwrap();
        assert!(store.macros(Action::Save(item.clone())).is_err());
        assert_eq!(
            fs::metadata(dir.path().join(FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
        store.set_enabled(1, false).unwrap();
        drop(store);
        let store = Store::open(dir.path().into()).unwrap().store;
        assert_eq!(store.macros(Action::List).unwrap(), vec![item.clone()]);
        assert!(store.macros(Action::Delete(item.name)).unwrap().is_empty());
        assert!(store.macros(Action::List).unwrap().is_empty());
    }
    #[test]
    fn reject_invalid_data_without_replacing_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap().store;
        let mut bad = sample();
        bad.steps[0].remove = usize::MAX;
        assert!(store.macros(Action::Save(bad)).is_err());
        fs::write(dir.path().join(FILE), "broken").unwrap();
        assert!(store.macros(Action::Save(sample())).is_err());
        assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), "broken");
    }
}
