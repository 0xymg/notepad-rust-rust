use super::{Item, PathBuf, Workspace};
use std::fs;
use std::path::Path;

pub(super) const MAX_ITEMS: usize = 20_000;
pub(super) const MAX_DEPTH: usize = 24;

pub(super) fn group(name: &str, items: Vec<Item>) -> Item {
    Item::Group {
        name: name.into(),
        items,
    }
}

pub(super) fn label(path: &Path) -> String {
    path.to_string_lossy()
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("/")
        .to_owned()
}

pub(in crate::editor) fn migrate(paths: Vec<PathBuf>) -> Workspace {
    let items = paths
        .into_iter()
        .filter(|p| p.is_absolute())
        .map(|p| {
            if p.is_dir() {
                Item::Directory(p)
            } else {
                Item::File(p)
            }
        })
        .collect::<Vec<_>>();
    Workspace {
        items: if items.is_empty() {
            vec![]
        } else {
            vec![group("Project", items)]
        },
        ..Default::default()
    }
}

pub(super) fn children<'a>(
    mut items: &'a mut Vec<Item>,
    route: &[usize],
) -> Option<&'a mut Vec<Item>> {
    for &i in route {
        let Item::Group { items: inner, .. } = items.get_mut(i)? else {
            return None;
        };
        items = inner;
    }
    Some(items)
}

pub(super) fn get<'a>(mut items: &'a [Item], route: &[usize]) -> Option<&'a Item> {
    let (&last, parents) = route.split_last()?;
    for &i in parents {
        let Item::Group { items: inner, .. } = items.get(i)? else {
            return None;
        };
        items = inner;
    }
    items.get(last)
}

pub(super) fn count(items: &[Item]) -> usize {
    items.len()
        + items
            .iter()
            .map(|item| {
                if let Item::Group { items, .. } = item {
                    count(items)
                } else {
                    0
                }
            })
            .sum::<usize>()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn relink(items: &mut [Item], old: &Path, new: &Path) -> bool {
    let mut changed = false;
    for item in items {
        match item {
            Item::Group { items, .. } => changed |= relink(items, old, new),
            Item::File(path) if path == old => {
                *path = new.to_owned();
                changed = true;
            }
            _ => {}
        }
    }
    changed
}

pub(super) fn collect(items: &[Item], files: &mut Vec<PathBuf>, dirs: &mut Vec<PathBuf>) {
    for item in items {
        match item {
            Item::Group { items, .. } => collect(items, files, dirs),
            Item::File(path) => files.push(path.clone()),
            Item::Directory(path) => dirs.push(path.clone()),
        }
    }
}

pub(super) fn import(
    paths: Vec<PathBuf>,
    depth: usize,
    mut budget: usize,
) -> Result<Vec<Item>, String> {
    fn walk(path: PathBuf, depth: usize, budget: &mut usize) -> Result<Item, String> {
        if depth > MAX_DEPTH || *budget == 0 {
            return Err("Workspace is too deep or too large".into());
        }
        *budget -= 1;
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.is_file() {
            return Ok(Item::File(path));
        }
        if !meta.is_dir() {
            return Err("Choose regular files or directories".into());
        }
        let mut entries = Vec::new();
        for entry in fs::read_dir(&path).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            let name = entry.file_name();
            let name = name.to_str().ok_or("Unsupported filename")?;
            if name.starts_with('.')
                || !(ty.is_file() || ty.is_dir())
                || (ty.is_dir() && matches!(name, "target" | "node_modules" | "build" | "dist"))
            {
                continue;
            }
            if entries.len() >= *budget {
                return Err("Workspace has more than 20,000 items".into());
            }
            entries.push((!ty.is_dir(), entry.path()));
        }
        entries.sort();
        let items = entries
            .into_iter()
            .map(|(_, child)| walk(child, depth + 1, budget))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(group(&label(&path), items))
    }
    paths
        .into_iter()
        .map(|p| walk(p, depth, &mut budget))
        .collect()
}

pub(super) fn move_item(items: &mut Vec<Item>, route: &mut [usize], down: bool) -> bool {
    let Some((i, parents)) = route.split_last_mut() else {
        return false;
    };
    let Some(siblings) = children(items, parents) else {
        return false;
    };
    let dest = if down { *i + 1 } else { i.saturating_sub(1) };
    if dest >= siblings.len() || *i == dest {
        return false;
    }
    siblings.swap(*i, dest);
    *i = dest;
    true
}

// Notepad++ stores an explicit list of files. Export live 0.9.6 roots as a
// snapshot without changing the project's in-memory search scope.
pub(super) fn expand(items: &mut [Item], depth: usize, budget: &mut usize) -> Result<(), String> {
    for item in items {
        match item {
            Item::Directory(path) => {
                let mut imported = import(vec![path.clone()], depth, *budget + 1)?;
                *budget -= count(&imported) - 1;
                *item = imported.remove(0);
            }
            Item::Group { items, .. } => expand(items, depth + 1, budget)?,
            Item::File(_) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Slot;
    use super::*;

    #[test]
    fn folding_and_moving_keep_subtrees_and_search_scope() {
        let mut slot = Slot::default();
        slot.workspace.items = vec![
            group(
                "A",
                vec![
                    group("src", vec![Item::File("/a.rs".into())]),
                    Item::File("/b.rs".into()),
                ],
            ),
            group("B", vec![]),
        ];
        slot.rebuild();
        assert_eq!(slot.rows.len(), 6);
        slot.toggle(&[0, 0]);
        assert_eq!(slot.rows.len(), 5);
        assert_eq!(slot.files.len(), 2);
        let mut path = [0, 0];
        assert!(!move_item(&mut slot.workspace.items, &mut path, false));
        assert!(move_item(&mut slot.workspace.items, &mut path, true));
        assert_eq!(path, [0, 1]);
        assert_eq!(
            get(&slot.workspace.items, &[0, 1, 0]),
            Some(&Item::File("/a.rs".into()))
        );
        slot.toggle(&[]);
        assert_eq!(slot.rows.len(), 1);
    }
}

/// Move a complete subtree into a project or a virtual folder. Validate both
/// routes before detaching anything, including the destination after removal.
pub(super) fn relocate(
    items: &mut Vec<Item>,
    from: &[usize],
    into: &[usize],
) -> Result<Vec<usize>, &'static str> {
    fn height(item: &Item) -> usize {
        match item {
            Item::Group { items, .. } => 1 + items.iter().map(height).max().unwrap_or(0),
            _ => 1,
        }
    }
    if from.len() < 2 || into.is_empty() {
        return Err("Projects stay at the workspace root");
    }
    if into.starts_with(from) {
        return Err("A folder cannot contain itself");
    }
    let (&at, parent) = from.split_last().unwrap();
    let item = get(items, from).ok_or("Project item changed")?;
    let Some(Item::Group { items: dest, .. }) = get(items, into) else {
        return Err("Drop onto a project or folder");
    };
    if height(item) + into.len() > MAX_DEPTH {
        return Err("Folder nesting limit reached");
    }
    if parent == into {
        return Err("Already in this folder");
    }
    if matches!(item, Item::File(_) | Item::Directory(_)) && dest.contains(item) {
        return Err("Already in the destination folder");
    }
    let mut route = into.to_vec();
    if route.starts_with(parent)
        && let Some(i) = route.get_mut(parent.len())
        && *i > at
    {
        *i -= 1;
    }
    let moved = children(items, parent).unwrap().remove(at);
    let list = children(items, &route).expect("validated project destination");
    route.push(list.len());
    list.push(moved);
    Ok(route)
}

#[cfg(test)]
mod drag_tests {
    use super::*;
    #[test]
    fn relink_updates_file_references_without_renaming_groups() {
        let old = Path::new("/src/lib.rs");
        let new = Path::new("/src/main.rs");
        let mut items = vec![group(
            "lib.rs",
            vec![Item::File(old.into()), Item::File("/other/lib.rs".into())],
        )];
        assert!(relink(&mut items, old, new));
        assert_eq!(
            items,
            vec![group(
                "lib.rs",
                vec![Item::File(new.into()), Item::File("/other/lib.rs".into())]
            )]
        );
        assert!(!relink(&mut items, old, new));
    }

    #[test]
    fn move_to_later_sibling_and_between_projects() {
        let file = Item::File("/src/app.rs".into());
        let mut items = vec![
            group(
                "One",
                vec![group("src", vec![file.clone()]), group("other", vec![])],
            ),
            group("Two", vec![]),
        ];
        let dest = relocate(&mut items, &[0, 0], &[0, 1]).unwrap();
        assert_eq!(dest, [0, 0, 0]);
        assert_eq!(get(&items, &[0, 0, 0, 0]), Some(&file));
        assert_eq!(relocate(&mut items, &[0, 0, 0, 0], &[1]).unwrap(), [1, 0]);
        assert_eq!(get(&items, &[1, 0]), Some(&file));
        assert_eq!(relocate(&mut items, &[0, 0, 0], &[0]).unwrap(), [0, 1]);
    }

    #[test]
    fn rejected_drops_leave_every_reference_intact() {
        let file = Item::File("/a".into());
        let mut items = vec![
            group(
                "A",
                vec![group("b", vec![group("c", vec![])]), file.clone()],
            ),
            group("B", vec![file]),
        ];
        let original = items.clone();
        for (src, dest) in [
            (&[0][..], &[1][..]),
            (&[0, 0], &[0, 0, 0]),
            (&[0, 0], &[0, 1]),
            (&[0, 1], &[1]),
            (&[0, 1], &[]),
            (&[0, 3], &[1]),
        ] {
            assert!(relocate(&mut items, src, dest).is_err());
            assert_eq!(items, original);
        }
    }
}
