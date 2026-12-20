use super::*;
use std::collections::HashSet;

fn paths(rows: &[Row], tabs: &[Tab]) -> Vec<(PathBuf, String)> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for group in rows.chunk_by(|a, b| a.target == b.target) {
        let first = &group[0];
        let (path, encoding) = match &first.target {
            Target::Disk(path) => (
                path.as_path(),
                first
                    .hit
                    .encoding_hint
                    .map(Encoding::label)
                    .unwrap_or_default(),
            ),
            Target::Buffer(id, ..) | Target::Paged(id) => {
                let Some(source) = tabs
                    .iter()
                    .find(|t| t.editor.entity_id() == *id)
                    .and_then(|t| t.file.as_ref())
                else {
                    continue;
                };
                (source.path(), source.encoding())
            }
        };
        if seen.insert(path.to_owned()) {
            paths.push((path.to_owned(), encoding.to_string()));
        }
    }
    paths
}

impl Pad {
    pub(super) fn result_paths(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        let paths = paths(&self.results.rows[self.results.scope()], &self.tabs);
        if paths.is_empty() {
            self.status = "No file paths in this selection".into();
            return;
        }
        if !open {
            self.result_copy = None;
            let mut text = String::new();
            for (path, _) in paths {
                let Some(path) = path.to_str() else {
                    self.status = "Cannot represent this path as text".into();
                    return;
                };
                text.push_str(path);
                text.push('\n');
            }
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.status = "File paths copied".into();
            return;
        }
        let tr = i18n::labels(self.settings.prefs.turkish);
        let confirm = (paths.len() > 10).then(|| {
            w.prompt(
                PromptLevel::Info,
                tr("Open selected files?"),
                Some(&paths.len().to_string()),
                &[tr("Cancel"), tr("Open")],
                cx,
            )
        });
        // Concurrent load_task calls invalidate the previous request. Wait for each tab.
        cx.spawn_in(w, async move |view, cx| {
            if let Some(confirm) = confirm
                && !matches!(confirm.await, Ok(1))
            {
                return;
            }
            for (path, hint) in paths {
                let Ok(Some(task)) = view.update_in(cx, |p, w, cx| {
                    if p.loading() || p.replacing(cx) {
                        return None;
                    }
                    Some(p.load_task(path, OpenMode::Text(hint), None, w, cx))
                }) else {
                    break;
                };
                task.await;
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::hit, paths};
    #[test]
    fn result_paths_keep_order_and_distinguish_equal_names() {
        let rows = [
            hit("/a/file.txt"),
            hit("/a/file.txt"),
            hit("/b/file.txt"),
            hit("/a/file.txt"),
        ];
        let selected = paths(&rows, &[]);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].0.to_str(), Some("/a/file.txt"));
        assert_eq!(selected[1].0.to_str(), Some("/b/file.txt"));
    }
}
