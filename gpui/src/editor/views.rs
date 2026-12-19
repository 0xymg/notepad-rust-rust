//! Window-local display options. Changing the layout never rewrites editor preferences.
use super::*;
use rspad::recovery::preferences::Preferences;

actions!(rspad, [FocusMode]);

#[derive(Action, Clone, Copy, PartialEq, Debug)]
#[action(namespace=rspad, no_json)]
pub(super) enum Sync {
    Vertical,
    Horizontal,
    Zoom,
}

#[derive(Action, Clone, Copy, PartialEq, Debug)]
#[action(namespace=rspad, no_json)]
pub(super) struct Level {
    depth: usize,
    unfold: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Options {
    pub focus: bool,
    vertical: bool,
    horizontal: bool,
    zoom: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            focus: false,
            vertical: false,
            horizontal: false,
            zoom: true,
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub options: Options,
    pub sizes: [Option<u8>; 2],
    link: Option<Link>,
}

struct Link {
    leader: EntityId,
    follower: Entity<EditorState>,
    origin: [Offset; 2],
    last: Offset,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Offset {
    x: Pixels,
    y: f64,
}

impl Offset {
    fn read(editor: &Entity<EditorState>, cx: &App) -> Self {
        let state = editor.read(cx);
        Self {
            x: state.scroll_offset().x,
            y: state.scroll_y_f64(),
        }
    }

    fn translated(self, [leader, follower]: [Self; 2]) -> Self {
        Self {
            x: (follower.x + self.x - leader.x).min(px(0.)),
            y: (follower.y + self.y - leader.y).min(0.),
        }
    }
}

pub(super) fn level_menu(unfold: bool) -> MenuItem {
    let title = if unfold { "Unfold Level" } else { "Fold Level" };
    MenuItem::submenu(
        Menu::new(title).items(
            (1..=8).map(|depth| MenuItem::action(depth.to_string(), Level { depth, unfold })),
        ),
    )
}

pub(super) fn sync_menu(options: Options) -> MenuItem {
    MenuItem::submenu(Menu::new("Synchronize Views").items([
        MenuItem::action("Vertical Scrolling", Sync::Vertical).checked(options.vertical),
        MenuItem::action("Horizontal Scrolling", Sync::Horizontal).checked(options.horizontal),
        MenuItem::action("Zoom", Sync::Zoom).checked(options.zoom),
    ]))
}

// Candidates arrive sorted by starting line, with unique starts.
fn at_level(rows: &[input::FoldRange], depth: usize) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut found = Vec::new();
    for row in rows {
        while ends.last().is_some_and(|&end| end < row.end_line) {
            ends.pop();
        }
        if ends.len() + 1 == depth {
            found.push(row.start_line);
        }
        ends.push(row.end_line);
    }
    found
}

impl Pad {
    pub(super) fn fold_level(&mut self, level: Level, cx: &mut Context<Self>) {
        if self.panes.comparing() {
            return;
        }
        let editor = &self.tabs[self.active].editor;
        let lines = at_level(editor.read(cx).fold_candidates(), level.depth);
        if lines.is_empty() {
            self.status = format!("No foldable blocks at level {}", level.depth);
        } else {
            editor.update(cx, |state, cx| {
                // Rebuild the projection once for the whole level. Keep
                // previously folded children when unfolding their parent.
                if level.unfold {
                    let keep: Vec<_> = state
                        .display_map()
                        .folded_ranges()
                        .iter()
                        .map(|fold| fold.start_line)
                        .filter(|row| lines.binary_search(row).is_err())
                        .collect();
                    state.unfold_all(cx);
                    state.set_initial_folded_lines(keep, cx);
                } else {
                    state.set_initial_folded_lines(lines, cx);
                }
            });
            self.status.clear();
            self.schedule(cx);
        }
        cx.notify();
    }

    pub(super) fn reveal_panels(&mut self) {
        if self.views.options.focus {
            self.views.options.focus = false;
            self.frame.dirty = true;
        }
    }

    pub(super) fn toggle_focus_mode(&mut self, cx: &mut Context<Self>) {
        self.views.options.focus = !self.views.options.focus;
        self.frame.dirty = true;
        cx.notify();
    }

    pub(super) fn toggle_sync(&mut self, mode: Sync, cx: &mut Context<Self>) {
        let options = &mut self.views.options;
        match mode {
            Sync::Horizontal => options.horizontal = !options.horizontal,
            Sync::Vertical => options.vertical = !options.vertical,
            Sync::Zoom => {
                options.zoom = !options.zoom;
                self.views.sizes = [None; 2];
            }
        }
        self.views.link = None;
        self.frame.dirty = true;
        cx.notify();
    }

    pub(super) fn view_zoom(&mut self, step: Option<i8>, w: &mut Window, cx: &mut Context<Self>) {
        if self.views.options.zoom || !self.panes.split() {
            self.change_settings(step.map_or(Change::ResetSize, Change::Zoom), w, cx);
        } else {
            let side = self.active_side();
            let mut prefs = self.settings.prefs;
            prefs.size = self.views.sizes[side].unwrap_or(prefs.size);
            if let Some(step) = step {
                prefs.zoom(step);
            } else {
                prefs.size = Preferences::default().size;
            }
            self.views.sizes[side] = Some(prefs.size);
            cx.notify();
        }
    }

    pub(super) fn prepare_views(&mut self, cx: &App) {
        if self.tabs.is_empty() {
            self.views.options.focus = false;
        }
        if !self.panes.split() {
            self.views.sizes = [None; 2];
        }
        let options = self.views.options;
        if self.panes.comparing() || !(options.horizontal || options.vertical) {
            self.views.link = None;
            return;
        }
        let Some([a, b]) = self.pane_indices() else {
            self.views.link = None;
            return;
        };
        let leader = &self.tabs[self.active].editor;
        let follower = self
            .panes
            .mirror()
            .unwrap_or(&self.tabs[if self.active == a { b } else { a }].editor);
        if self
            .views
            .link
            .as_ref()
            .is_some_and(|link| link.leader == leader.entity_id() && link.follower == *follower)
        {
            return;
        }
        let last = Offset::read(leader, cx);
        self.views.link = Some(Link {
            leader: leader.entity_id(),
            follower: follower.clone(),
            origin: [last, Offset::read(follower, cx)],
            last,
        });
    }

    // Only the active editor drives the other pane. A short follower clamping
    // its scroll position must never pull the active editor back.
    pub(super) fn sync_scroll(&mut self, source: &Entity<EditorState>, cx: &mut Context<Self>) {
        let Some(link) = self.views.link.as_mut() else {
            return;
        };
        if source.entity_id() != link.leader
            || self.panes.comparing()
            || self
                .tabs
                .get(self.active)
                .is_none_or(|t| t.editor != *source)
        {
            return;
        }
        let offset = Offset::read(source, cx);
        let last = std::mem::replace(&mut link.last, offset);
        let options = self.views.options;
        let horizontal = options.horizontal && last.x != offset.x;
        let vertical = options.vertical && last.y != offset.y;
        if !horizontal && !vertical {
            return;
        }
        let target = offset.translated(link.origin);
        link.follower.update(cx, |state, cx| {
            let y = if vertical {
                target.y
            } else {
                state.scroll_y_f64()
            };
            if horizontal {
                state.set_scroll_offset(point(target.x, px(y as f32)), cx);
            }
            state.set_scroll_y_f64(y, cx);
        });
    }

    pub(super) fn reset_scroll_link(&mut self) {
        self.views.link = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{Offset, at_level, input, px};
    #[test]
    fn folds_are_grouped_by_nesting_and_preserve_siblings() {
        let rows =
            [(0, 18), (1, 8), (2, 5), (10, 16), (21, 30)].map(|(a, b)| input::FoldRange::new(a, b));
        assert_eq!(at_level(&rows, 1), [0, 21]);
        assert_eq!(at_level(&rows, 2), [1, 10]);
        assert_eq!(at_level(&rows, 3), [2]);
        assert!(at_level(&rows, 4).is_empty());
    }
    #[test]
    fn linked_scroll_preserves_relative_offsets_and_fractional_positions() {
        let at = |x, y| Offset { x: px(x), y };
        let pair = [at(-10., -95.25), at(-5., -12.5)];
        assert_eq!(at(-25., -100.).translated(pair), at(-20., -17.25));
        assert_eq!(at(0., 0.).translated(pair), at(0., 0.));
    }
}
