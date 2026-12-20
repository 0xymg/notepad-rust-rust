//! An explicit session file is a list of references, never a recovery checkpoint.
//! Do not serialize drafts, file revisions, directory trees, or recent history.
use super::{Layout, Record, Session, TabGroups};
use crate::{document::Source, encoding::Encoding};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TABS: usize = 256;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFile {
    version: u8,
    pub active: usize,
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "TabGroups::is_empty")]
    pub groups: TabGroups,
    tabs: Vec<Reference>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewState {
    pub pane: usize,
    pub selection: (usize, usize),
    pub first_visible_line: usize,
    pub horizontal_offset: u32,
    pub folded_lines: Vec<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub path: PathBuf,
    pub hint: String,
    pub page: u64,
    pub language: Option<String>,
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_color: Option<u8>,
    pub wrap: bool,
    pub cursor: (u32, u32),
    pub scroll_y: Option<f64>,
    pub bookmarks: Vec<usize>,
    #[serde(skip)]
    pub view: Option<ViewState>,
}

pub struct Opened {
    pub records: Vec<(usize, Record<String>, String)>,
    pub skipped: usize,
    pub active: usize,
    pub layout: Option<Layout>,
    pub groups: TabGroups,
    pub views: std::collections::HashMap<usize, ViewState>,
}

impl SessionFile {
    pub fn capture<T>(window: Session<T>) -> Result<Self, String> {
        Self::capture_with_views(window, std::iter::repeat(None))
    }

    pub fn capture_with_views<T>(
        window: Session<T>,
        views: impl IntoIterator<Item = Option<ViewState>>,
    ) -> Result<Self, String> {
        let mut ids = Vec::new();
        let mut tabs = Vec::new();
        let mut views = views.into_iter();
        for tab in window.tabs {
            let view = views.next().flatten();
            ids.push(tab.file.as_ref().map(|_| tabs.len()));
            if let Some(file) = tab.file {
                tabs.push(Reference {
                    path: file.path().into(),
                    hint: file.legacy_hint().into(),
                    page: file.page().map_or(0, |p| p.index),
                    language: tab.manual_language,
                    pinned: tab.pinned,
                    read_only: tab.read_only,
                    tab_color: tab.tab_color,
                    wrap: tab.wrap,
                    cursor: tab.cursor,
                    scroll_y: tab.scroll_y,
                    bookmarks: tab.bookmarks,
                    view,
                });
            }
        }
        let index = |i: usize| ids.get(i).copied().flatten();
        let active = index(window.active);
        let layout = window.layout.and_then(|layout| {
            active?;
            Some(match layout {
                Layout::Split { left, right } => Layout::Split {
                    left: index(left)?,
                    right: index(right)?,
                },
                other => other,
            })
        });
        let mut file = Self::from_references(active.unwrap_or(0), layout, tabs)?;
        if layout.is_some() {
            file.groups = TabGroups {
                right: window.groups.right.into_iter().filter_map(index).collect(),
                shared: window.groups.shared.into_iter().filter_map(index).collect(),
                stacked: window.groups.stacked,
            };
        }
        Ok(file)
    }

    pub fn from_references(
        active: usize,
        layout: Option<Layout>,
        tabs: Vec<Reference>,
    ) -> Result<Self, String> {
        let result = Self {
            version: 1,
            active,
            layout,
            groups: TabGroups::default(),
            tabs,
        };
        result.validate()?;
        Ok(result)
    }

    pub fn references(&self) -> &[Reference] {
        &self.tabs
    }

    fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("Unsupported session format".into());
        }
        if self.tabs.is_empty() || self.tabs.len() > MAX_TABS || self.active >= self.tabs.len() {
            return Err("A session needs 1–256 files and a valid active tab".into());
        }
        let right: HashSet<_> = self.groups.right.iter().copied().collect();
        let shared: HashSet<_> = self.groups.shared.iter().copied().collect();
        if right.len() != self.groups.right.len()
            || shared.len() != self.groups.shared.len()
            || !shared.is_subset(&right)
            || right.iter().any(|&i| i >= self.tabs.len())
        {
            return Err("Invalid tab groups".into());
        }
        let mut paths = HashSet::new();
        for tab in &self.tabs {
            if !tab.path.is_absolute()
                || !paths.insert(&tab.path)
                || (!tab.hint.is_empty() && Encoding::from_label(&tab.hint).is_none())
                || tab.bookmarks.iter().any(|&r| r > u32::MAX as usize)
                || tab.language.as_ref().is_some_and(|id| id.len() > 512)
            {
                return Err("Invalid or duplicate session entry".into());
            }
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_manifest(path, &bytes)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        Self::from_json(&read_manifest(path)?)
    }

    pub fn from_json(data: &[u8]) -> Result<Self, String> {
        if data.len() > MAX_BYTES {
            return Err("Session exceeds 4 MiB".into());
        }
        let result: Self =
            serde_json::from_slice(data).map_err(|_| "Invalid NotepadRR session file")?;
        result.validate()?;
        Ok(result)
    }

    pub fn open(self, mut existing: HashSet<PathBuf>) -> Result<Opened, String> {
        let count = self.tabs.len();
        let mut records = Vec::new();
        let mut views = std::collections::HashMap::new();
        let mut total = 0usize;
        for (i, tab) in self.tabs.into_iter().enumerate() {
            if !existing.insert(tab.path.clone()) {
                continue;
            }
            let Ok(mut opened) = Source::open_with_hint(&tab.path, &tab.hint) else {
                continue;
            };
            if tab.page != 0
                && let Ok(page) = opened.0.read_page(tab.page)
            {
                opened = page;
            }
            let (source, text) = opened;
            total += text.len();
            if total > 128 * 1024 * 1024 {
                return Err("Session exceeds 128 MiB of loaded text".into());
            }
            let record = Record {
                file: Some(source),
                title: String::new(),
                draft: None,
                output_encoding: None,
                classic_mac: false,
                crlf: false,
                rtl: None,
                manual_language: tab.language,
                pinned: tab.pinned,
                read_only: tab.read_only,
                tab_color: tab.tab_color,
                wrap: tab.wrap,
                cursor: tab.cursor,
                scroll_y: tab.scroll_y,
                bookmarks: tab.bookmarks,
            };
            if let Some(view) = tab.view {
                views.insert(i, view);
            }
            records.push((i, record, text));
        }
        Ok(Opened {
            skipped: count - records.len(),
            records,
            active: self.active,
            layout: self.layout,
            groups: self.groups,
            views,
        })
    }
}

pub fn write_manifest(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_BYTES {
        return Err("Session exceeds 4 MiB".into());
    }
    crate::document::write_new_export(path, bytes)
}

pub fn read_manifest(path: &Path) -> Result<Vec<u8>, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a regular session file".into());
    }
    let mut data = Vec::new();
    f.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > MAX_BYTES {
        return Err("Session exceeds 4 MiB".into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn record(path: &Path) -> Record<String> {
        fs::write(path, "saved text").unwrap();
        Record {
            file: Some(Source::open(path).unwrap().0),
            manual_language: Some("rust".into()),
            output_encoding: None,
            classic_mac: false,
            crlf: false,
            rtl: None,
            title: "private title".into(),
            pinned: true,
            read_only: true,
            tab_color: Some(2),
            wrap: true,
            scroll_y: Some(-45.),
            cursor: (2, 1),
            draft: Some("unsaved secret".into()),
            bookmarks: vec![0, 2],
        }
    }
    #[test]
    fn only_references_travel_and_untitled_tabs_remap_layout() {
        let d = tempfile::tempdir().unwrap();
        let mut tab = record(&d.path().join("draft"));
        tab.file = None;
        let first = d.path().join("İstanbul #1.txt");
        let last = d.path().join("second");
        let session = Session {
            active: 2,
            layout: Some(Layout::Split { left: 1, right: 2 }),
            groups: TabGroups {
                right: vec![0, 1, 2],
                shared: vec![0, 1],
                stacked: true,
            },
            tabs: vec![tab, record(&first), record(&last)],
            ..Default::default()
        };
        let path = d.path().join("work.nrrsession");
        let file = SessionFile::capture(session).unwrap();
        file.save(&path).unwrap();
        assert!(file.save(&path).is_err());
        let json = fs::read_to_string(&path).unwrap();
        for private in [
            "unsaved secret",
            "saved text",
            "private title",
            "draft",
            "stamp",
            "recent",
        ] {
            assert!(!json.contains(private));
        }
        fs::write(&last, "later").unwrap();
        let loaded = SessionFile::read(&path)
            .unwrap()
            .open(HashSet::new())
            .unwrap();
        assert_eq!(loaded.layout, Some(Layout::Split { left: 0, right: 1 }));
        assert_eq!(loaded.active, 1);
        assert_eq!(
            loaded.groups,
            TabGroups {
                right: vec![0, 1],
                shared: vec![0],
                stacked: true
            }
        );
        assert!(loaded.records[1].1.pinned);
        assert!(loaded.records[1].1.read_only);
        assert_eq!(loaded.records[1].1.tab_color, Some(2));
        assert_eq!(loaded.records[1].1.bookmarks, [0, 2]);
        assert_eq!(loaded.records[1].2, "later");
        fs::remove_file(first).unwrap();
        let partial = SessionFile::read(&path)
            .unwrap()
            .open(HashSet::new())
            .unwrap();
        assert_eq!((partial.skipped, partial.records[0].0), (1, 1));
        assert_eq!(file.open(HashSet::from([last])).unwrap().skipped, 2);
    }
    #[test]
    fn rejects_invalid_and_oversized_manifests() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test");
        assert!(SessionFile::capture(Session::<String>::default()).is_err());
        let mut file = SessionFile::capture(Session {
            tabs: vec![record(&p)],
            ..Default::default()
        })
        .unwrap();
        file.tabs[0].path = "relative".into();
        assert!(file.validate().is_err());
        fs::write(&p, vec![b' '; MAX_BYTES + 1]).unwrap();
        assert!(SessionFile::read(&p).is_err());
        fs::write(&p, b"{}").unwrap();
        assert!(SessionFile::read(&p).is_err());
    }
}
