//! Window ownership and routing. A tab belongs to exactly one Pad.
use super::*;
use async_channel::{Receiver, Sender};
use finder::Request;
#[cfg(not(target_os = "linux"))]
use finder::Template;
use rspad::cli::Item;
use rspad::search::Hit;

const MOVE_BLOCKED: &str = "Finish file operations and close Compare before moving a tab";

type Revisions = (Vec<(EntityId, u64)>, [u64; 3]);

// A discard prompt can outlive edits, project changes and entire windows.
// Only the exact set of idle windows seen at prompt time can be discarded.
#[derive(PartialEq, Eq)]
pub(super) struct QuitSnapshot(Vec<(EntityId, Revisions)>);

impl QuitSnapshot {
    pub(super) fn permits(&self, current: Option<Self>) -> bool {
        current.as_ref() == Some(self)
    }
}

struct Entry {
    window: AnyWindowHandle,
    view: WeakEntity<Pad>,
    files: Sender<Item>,
}

#[derive(Default)]
struct Desktop {
    windows: Vec<Entry>,
}
impl Global for Desktop {}

pub(super) fn register(cx: &mut App) {
    cx.set_global(Desktop::default());
    cx.on_window_closed(|cx, id| {
        let windows = &mut cx.global_mut::<Desktop>().windows;
        let old = windows.len();
        windows.retain(|entry| entry.window.window_id() != id);
        if windows.len() < old
            && let Some(view) = windows.first().map(|e| e.view.clone())
        {
            cx.defer(move |cx| {
                let _ = view.update(cx, |pad, cx| pad.write_later(true, cx));
            });
        }
    })
    .detach();
}

// Decide before allocating a window. receive_item and focus_existing still
// handle activation, line positions and monitoring in the owning window.
fn needs_window(batch: &[Item], mut is_open: impl FnMut(&std::path::Path) -> bool) -> bool {
    batch.is_empty()
        || batch.iter().any(|request| match request {
            Item::File(path, _) | Item::Log(path) => !is_open(path),
            _ => true,
        })
}

pub(crate) fn route_files(requests: Receiver<Request>, cx: &mut App) {
    // A CLI receipt expires after 20 seconds. A slow session restore or an
    // unanswered Finder save panel must not hold up the CLI inbox.
    enum Delivery {
        Launch(rspad::cli::Launch),
        #[cfg(not(target_os = "linux"))]
        New(Template, PathBuf),
    }
    let (ready, pending) = async_channel::bounded(8);
    cx.spawn(async move |cx| {
        while let Ok(request) = requests.recv().await {
            let delivery = match request {
                #[cfg(target_os = "linux")]
                request => match linux::receive(request, cx) {
                    Some(launch) => Delivery::Launch(launch),
                    None => continue,
                },
                #[cfg(not(target_os = "linux"))]
                Request::Cli(id) => {
                    let Ok(launch) = cx
                        .background_spawn(async move { rspad::cli::receive(&id) })
                        .await
                    else {
                        continue;
                    };
                    Delivery::Launch(launch)
                }
                #[cfg(not(target_os = "linux"))]
                Request::Open(paths) => Delivery::Launch(rspad::cli::Launch {
                    new_window: false,
                    items: paths.into_iter().map(|p| Item::File(p, None)).collect(),
                }),
                #[cfg(not(target_os = "linux"))]
                Request::New(template, directory) => Delivery::New(template, directory),
            };
            if ready.send(delivery).await.is_err() {
                break;
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(delivery) = pending.recv().await {
            // Route the entire invocation together, including during cold start.
            let (mut sender, parent) = loop {
                let target = cx.update(|cx| {
                    let entries = &cx.global::<Desktop>().windows;
                    let entry = entries
                        .iter()
                        .find(|e| Some(e.window) == cx.active_window())
                        .or_else(|| entries.last())?;
                    let view = entry.view.upgrade()?;
                    if view.read(cx).loading() {
                        return None;
                    }
                    Some((entry.files.clone(), view))
                });
                if let Some(target) = target {
                    break target;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(20))
                    .await;
            };
            let (new_window, batch) = match delivery {
                Delivery::Launch(launch) => (launch.new_window, launch.items),
                #[cfg(not(target_os = "linux"))]
                Delivery::New(template, directory) => {
                    // A URL only suggests a destination. Allocate a window only
                    // after the user confirms and creation succeeds.
                    let dialog =
                        cx.update(|cx| cx.prompt_for_new_path(&directory, Some(template.name())));
                    let Ok(Ok(Some(target))) = dialog.await else {
                        continue;
                    };
                    match cx
                        .background_spawn(async move { template.create(target) })
                        .await
                    {
                        Ok(path) if template == Template::Rich => {
                            cx.update(|cx| cx.open_with_system(&path));
                            continue;
                        }
                        Ok(path) => (false, vec![Item::File(path, None)]),
                        Err(error) => {
                            parent.update(cx, |pad, cx| {
                                pad.status = format!("Could not create file · {error}");
                                cx.notify();
                            });
                            continue;
                        }
                    }
                }
            };
            let allocate = cx.update(|cx| {
                (new_window || parent.read(cx).settings.extra.new_window)
                    && needs_window(&batch, |path| {
                        cx.global::<Desktop>().windows.iter().any(|entry| {
                            entry.view.upgrade().is_some_and(|view| {
                                view.read(cx)
                                    .tabs
                                    .iter()
                                    .any(|tab| tab.file.as_ref().is_some_and(|s| s.path() == path))
                            })
                        })
                    })
            });
            if allocate {
                let task = cx.update(|cx| Pad::open_additional(parent.clone(), cx));
                match task.await {
                    Ok((handle, _)) => {
                        let Some(dest) = cx.update(|cx| {
                            cx.global::<Desktop>()
                                .windows
                                .iter()
                                .find(|e| e.window == handle)
                                .map(|e| e.files.clone())
                        }) else {
                            continue;
                        };
                        sender = dest;
                    }
                    Err(e) => {
                        parent.update(cx, |p, cx| {
                            p.status = e.to_string();
                            cx.notify();
                        });
                        continue;
                    }
                }
            }
            for item in batch {
                let _ = sender.try_send(item);
            }
        }
    })
    .detach();
}

impl Pad {
    pub(super) fn attach(&self, w: &Window, cx: &mut Context<Self>) {
        let (files, requests) = async_channel::unbounded();
        let entry = Entry {
            window: self.handle,
            view: cx.weak_entity(),
            files,
        };
        cx.global_mut::<Desktop>().windows.push(entry);
        Self::receive_files(requests, w, cx);
    }

    pub(super) fn peers(&self, cx: &App) -> Vec<Entity<Self>> {
        cx.global::<Desktop>()
            .windows
            .iter()
            .filter(|e| e.window != self.handle)
            .filter_map(|e| e.view.upgrade())
            .collect()
    }

    pub(super) fn busy(&self) -> bool {
        self.projects.slots.iter().any(|s| s.busy)
            || self.writing_files
            || self.library.busy
            || self.tabs.iter().any(|t| t.saving || t.reading)
    }

    pub(super) fn unsaved(&self) -> bool {
        self.tabs.iter().any(Tab::dirty) || self.projects.slots.iter().any(|s| s.workspace.dirty)
    }

    pub(super) fn peer_busy(&self, cx: &App) -> bool {
        self.peers(cx).iter().any(|peer| peer.read(cx).busy())
    }

    pub(super) fn replacing(&self, cx: &App) -> bool {
        self.writing_files || self.peers(cx).iter().any(|p| p.read(cx).writing_files)
    }

    pub(super) fn quit_snapshot(&self, cx: &Context<Self>) -> Option<QuitSnapshot> {
        let capture =
            |pad: &Pad, id| (!pad.busy() && !pad.loading()).then(|| (id, pad.revisions()));
        let mut windows = vec![capture(self, cx.entity_id())?];
        for peer in self.peers(cx) {
            windows.push(capture(peer.read(cx), peer.entity_id())?);
        }
        Some(QuitSnapshot(windows))
    }

    fn revisions(&self) -> Revisions {
        (
            self.tabs
                .iter()
                .map(|t| (t.editor.entity_id(), t.revision))
                .collect(),
            std::array::from_fn(|i| self.projects.slots[i].revision),
        )
    }

    pub(super) fn confirm_close(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.peers(cx).is_empty() {
            return self.confirm_quit(w, cx);
        }
        if self.busy() || self.loading() {
            self.status = "Wait for file operations to finish".into();
            cx.notify();
            return false;
        }
        if !self.unsaved() {
            return true;
        }
        let revisions = self.revisions();
        let tr = i18n::labels(self.settings.prefs.turkish);
        let prompt = w.prompt(
            PromptLevel::Warning,
            tr("Discard changes in this window?"),
            Some(tr(
                "Unsaved documents and projects in this window will be removed from recovery.",
            )),
            &[tr("Cancel"), tr("Discard and Close")],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(1) = prompt.await {
                let _ = view.update_in(cx, |pad, w, cx| {
                    if pad.revisions() == revisions
                        && !pad.busy()
                        && !pad.loading()
                        && !pad.peers(cx).is_empty()
                    {
                        w.remove_window();
                    }
                });
            }
        })
        .detach();
        false
    }

    pub(super) fn focus_existing(
        &self,
        path: &std::path::Path,
        hit: Option<&Hit>,
        log: bool,
        location: Option<(u32, u32)>,
        cx: &mut Context<Self>,
    ) -> bool {
        for peer in self.peers(cx) {
            let pad = peer.read(cx);
            if let Some(tab) = pad
                .tabs
                .iter()
                .find(|t| t.file.as_ref().is_some_and(|s| s.path() == path))
            {
                let id = tab.editor.entity_id();
                let handle = pad.handle;
                let hit = hit.cloned();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, w, cx| {
                        peer.update(cx, |p, cx| {
                            if let Some(i) = p.tabs.iter().position(|t| t.editor.entity_id() == id)
                            {
                                w.activate_window();
                                if let Some(file) = &p.tabs[i].file {
                                    let path = file.path().to_owned();
                                    p.remember_directory(&path, cx);
                                }
                                p.select(i, w, cx);
                                if log && p.tabs[i].monitor.is_none() {
                                    p.toggle_monitor(w, cx);
                                }
                                if let Some(pos) = location {
                                    p.terminal_goto(pos, w, cx);
                                }
                                if let Some(hit) = hit {
                                    p.highlight_hit(&hit, w, cx);
                                }
                            }
                        })
                    });
                });
                return true;
            }
        }
        false
    }

    pub(super) fn open_additional(
        parent: Entity<Self>,
        cx: &mut App,
    ) -> Task<anyhow::Result<(AnyWindowHandle, Entity<Self>)>> {
        let mut options = crate::window_options(cx);
        if let Some(WindowBounds::Windowed(bounds)) = &mut options.window_bounds {
            let offset = px(22. * (cx.global::<Desktop>().windows.len() % 5) as f32);
            bounds.origin.x += offset;
            bounds.origin.y += offset;
        }
        gpui_kit::open_window(options, cx, move |w, cx| {
            cx.new(|cx| Self::new(w, cx, WindowSource::Parent(parent)))
        })
    }

    fn transfer_blocked(&self) -> bool {
        self.busy() || self.loading() || self.panes.comparing()
    }

    pub(super) fn new_window(&mut self, tab: Option<EntityId>, cx: &mut Context<Self>) {
        if self.loading() {
            self.status = "Wait for session restore to finish".into();
            cx.notify();
            return;
        }
        // Avoid opening an empty window for a move we already know will fail.
        // Recheck both ends in transfer after asynchronous window creation.
        if tab.is_some() && self.transfer_blocked() {
            self.status = MOVE_BLOCKED.into();
            cx.notify();
            return;
        }
        let task = Self::open_additional(cx.entity(), cx);
        cx.spawn(async move |source, cx| match task.await {
            Ok((_, target)) => {
                if let Some(id) = tab
                    && let Some(source) = source.upgrade()
                {
                    cx.update(|cx| Self::transfer(source, target, id, usize::MAX, cx));
                }
            }
            Err(e) => {
                let _ = source.update(cx, |p, cx| {
                    p.status = format!("Cannot open window · {e}");
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn move_other(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let id = self.tabs[self.active].editor.entity_id();
        let peers = self.peers(cx);
        if peers.is_empty() {
            self.new_window(Some(id), cx);
            return;
        }
        let tr = i18n::labels(self.settings.prefs.turkish);
        let mut names = vec![tr("Cancel").to_string()];
        names.extend(peers.iter().enumerate().map(|(i, peer)| {
            let p = peer.read(cx);
            format!(
                "{} · {}",
                i + 1,
                p.tabs
                    .get(p.active)
                    .map_or(tr("Welcome"), |t| t.title.as_str())
            )
        }));
        let labels = names.iter().map(String::as_str).collect::<Vec<_>>();
        let answer = w.prompt(
            PromptLevel::Info,
            tr("Move tab to window"),
            Some(&self.tabs[self.active].title),
            &labels,
            cx,
        );
        cx.spawn(async move |source, cx| {
            if let Ok(choice) = answer.await
                && let Some(target) = choice.checked_sub(1).and_then(|i| peers.get(i))
                && let Some(source) = source.upgrade()
            {
                cx.update(|cx| Self::transfer(source, target.clone(), id, usize::MAX, cx));
            }
        })
        .detach();
    }

    pub(super) fn drop_tab(&mut self, id: EntityId, to: usize, cx: &mut Context<Self>) {
        if self.tabs.iter().any(|t| t.editor.entity_id() == id) {
            self.reorder(id, to.min(self.tabs.len() - 1), cx);
        } else if let Some(source) = self
            .peers(cx)
            .into_iter()
            .find(|p| p.read(cx).tabs.iter().any(|t| t.editor.entity_id() == id))
        {
            let target = cx.entity();
            cx.defer(move |cx| Self::transfer(source, target, id, to, cx));
        }
    }

    fn transfer(source: Entity<Self>, target: Entity<Self>, id: EntityId, to: usize, cx: &mut App) {
        let from = source.read(cx).handle;
        let dest = target.read(cx).handle;
        if from == dest {
            return;
        }
        if source.read(cx).transfer_blocked() || target.read(cx).transfer_blocked() {
            source.update(cx, |p, cx| {
                p.status = MOVE_BLOCKED.into();
                cx.notify();
            });
            return;
        }
        // Acquire both windows before detaching anything. No await or fallible
        // open between removal and insertion, even when a window was closed.
        let _ = dest.update(cx, |_, w, cx| {
            let Ok(Some(mut tab)) = from.update(cx, |_, old, cx| {
                source.update(cx, |p, cx| {
                    let index = p.tabs.iter().position(|t| t.editor.entity_id() == id)?;
                    let current = p.tabs[p.active].editor.entity_id();
                    p.stop_recording();
                    let other = p.panes.remove(id);
                    let tab = p.tabs.remove(index);
                    if p.tabs.is_empty() {
                        p.show_welcome(old, cx);
                    } else {
                        let keep = if current != id { Some(current) } else { other };
                        let next = p
                            .tabs
                            .iter()
                            .position(|t| Some(t.editor.entity_id()) == keep)
                            .unwrap_or(index.min(p.tabs.len() - 1));
                        p.select(next, old, cx);
                    }
                    Some(tab)
                })
            }) else {
                return;
            };
            tab.editor.update(cx, |state, cx| {
                state.dismiss_lsp_overlays(cx);
                state.nrr_move_to_window(w, cx);
            });
            target.update(cx, |p, cx| {
                (tab._edits, tab._changes, tab._cursor) = Self::subscriptions(&tab.editor, w, cx);
                if let Some(file) = &tab.file {
                    p.remember(Recent::from(file), cx);
                }
                let boundary = p.tabs.partition_point(|t| t.pinned);
                let index = if tab.pinned {
                    to.min(boundary)
                } else {
                    to.clamp(boundary, p.tabs.len())
                };
                if !p.tabs.is_empty() && index <= p.active {
                    p.active += 1;
                }
                p.tabs.insert(index, tab);
                p.counter = p.counter.max(source.read(cx).counter);
                p.select(index, w, cx);
                w.activate_window();
                p.write_later(false, cx);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::needs_window;
    use rspad::cli::Item;
    use std::path::Path;

    #[test]
    fn discard_confirmation_expires_when_any_window_changes() {
        use super::{EntityId, QuitSnapshot};
        let window = |id: u64, revision, project| {
            (
                EntityId::from(id),
                (vec![(EntityId::from(id + 10), revision)], [0, project, 0]),
            )
        };
        let first = window(1, 1, 0);
        let other = window(2, 3, 1);
        let approved = QuitSnapshot(vec![first.clone(), other.clone()]);
        assert!(approved.permits(Some(QuitSnapshot(vec![first.clone(), other.clone()]))));
        assert!(!approved.permits(None));
        assert!(!approved.permits(Some(QuitSnapshot(vec![first.clone()]))));
        for changed in [window(2, 4, 1), window(2, 3, 2), window(3, 3, 1)] {
            assert!(!approved.permits(Some(QuitSnapshot(vec![first.clone(), changed]))));
        }
        assert!(!approved.permits(Some(QuitSnapshot(vec![first, other, window(3, 0, 0)]))));
    }

    #[test]
    fn already_open_batches_do_not_leave_empty_windows() {
        let open = |p: &Path| p == Path::new("/test/İzmir.txt");
        let mut batch = vec![Item::File("/test/İzmir.txt".into(), None)];
        assert!(!needs_window(&batch, open));
        batch.push(Item::File("/test/İzmir.txt".into(), Some((8, 3))));
        batch.push(Item::Log("/test/İzmir.txt".into()));
        assert!(!needs_window(&batch, open));
        batch.push(Item::File("/test/new.txt".into(), None));
        assert!(needs_window(&batch, open));
        assert!(needs_window(&[Item::Text("draft".into())], open));
        assert!(needs_window(&[], open));
    }
}
