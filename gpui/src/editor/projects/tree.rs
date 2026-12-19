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
