//! A project folder is a logical group, independent of the files' locations.
use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Workspace {
    pub source: Option<Source>,
    pub items: Vec<Item>,
    pub dirty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Group { name: String, items: Vec<Item> },
    File(PathBuf),
    // Folder roots added by 0.9.6 track directory contents between searches.
    Directory(PathBuf),
}
