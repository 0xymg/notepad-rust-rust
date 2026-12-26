//! Render just the visible strip of the active editor's display map. No
//! second buffer, selection, or syntax parser is needed for navigation.
use super::*;
use std::{cell::Cell, rc::Rc};

const STEP: f64 = 4.;

#[derive(Default)]
pub(super) struct Map {
    layout: Rc<Cell<Option<Layout>>>,
    drag: Option<(f64, f64)>,
}

#[derive(Clone, Copy)]
struct Layout {
    origin: f64,
    line: f64,
    first: usize,
    last: usize,
    top: f64,
    visible: f64,
    max_top: f64,
    travel: f64,
}

impl Layout {
    fn new(rows: usize, height: f64, viewport: f64, line: f64, scroll: f64, origin: f64) -> Self {
        let capacity = ((height / STEP).floor() as usize).max(1);
        let visible = (viewport / line).clamp(1., rows.max(1) as f64);
        let max_top = (rows as f64 - visible).max(0.);
        let top = (scroll / line).clamp(0., max_top);
        let first = (rows.saturating_sub(capacity) as f64 * top / max_top.max(1.)).round() as usize;
        let travel = ((rows.min(capacity) as f64 - visible) * STEP).max(1.);
        Self {
            origin,
            line,
            first,
            last: rows.min(first + capacity),
            top,
            visible,
            max_top,
            travel,
        }
    }
    fn marker(self) -> f64 {
        self.origin + (self.top - self.first as f64) * STEP
    }
    fn click(self, y: f64) -> f64 {
        if (self.marker()..=self.marker() + self.visible * STEP).contains(&y) {
            return self.top;
        }
        (self.first as f64 + (y - self.origin) / STEP - self.visible / 2.).clamp(0., self.max_top)
    }
    fn drag(self, start: f64, dy: f64) -> f64 {
        (start + dy * self.max_top / self.travel).clamp(0., self.max_top)
    }
}

fn pixels(y: Pixels) -> f64 {
    f32::from(y) as f64
}

impl Pad {
    pub(super) fn toggle_map(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.close_tools(w, cx);
        self.frame.dirty = true;
        if self.map.take().is_none() {
            if self.panes.comparing() {
                self.exit_review(w, cx);
            }
            self.outline = None;
            self.map = Some(Map::default());
        }
        cx.notify();
    }

    fn scroll_map(&self, layout: Layout, target: f64, cx: &mut Context<Self>) {
        self.tabs[self.active].editor.update(cx, |state, cx| {
            state.set_scroll_y_f64(-target * layout.line, cx)
        });
    }

    pub(super) fn map_panel(
        &self,
        colors: chrome::Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let layout = self.map.as_ref()?.layout.clone();
        let editor = self.tabs[self.active].editor.clone();
        let chrome::Colors {
            soft,
            line,
            bg,
            ink,
            muted,
        } = colors;
        let strip = canvas(
            move |bounds, _, cx| {
                let state = editor.read(cx);
                let display = state.display_map();
                let line = pixels(state.line_height().unwrap_or(px(18.))).max(1.);
                let metrics = Layout::new(
                    display.display_row_count(),
                    pixels(bounds.size.height),
                    pixels(state.input_bounds().size.height),
                    line,
                    -state.scroll_y_f64(),
                    pixels(bounds.origin.y),
                );
                layout.set(Some(metrics));
                let cursor = display.offset_to_display_row(state.cursor(), false);
                let text = display.text();
                let rows = (metrics.first..metrics.last)
                    .map(|row| {
                        let start = display.display_row_column_to_offset(row, 0).min(text.len());
                        let mut end = display
                            .display_row_column_to_offset(row, 320)
                            .min(text.len());
                        while end > start && !text.is_char_boundary(end) {
                            end -= 1;
                        }
                        if start >= end || !text.is_char_boundary(start) {
                            return String::new();
                        }
                        text.slice(start..end)
                            .chars()
                            .take(90)
                            .take_while(|c| !matches!(c, '\n' | '\r'))
                            .collect::<String>()
                            .replace('\t', "    ")
                    })
                    .collect::<Vec<_>>();
                (metrics, cursor, rows)
            },
            move |bounds, (metrics, cursor, rows), w, cx| {
                let x = bounds.origin.x;
                let block = |y: f64, h: f64| {
                    Bounds::new(
                        point(x, px(y as f32)),
                        size(bounds.size.width, px(h as f32)),
                    )
                };
                let mark = metrics.marker();
                let height = metrics.visible * STEP;
                w.paint_quad(fill(block(mark, height), rgba(ink << 8 | 0x20)));
                for y in [mark, mark + height - 1.] {
                    w.paint_quad(fill(block(y, 1.), rgba(ink << 8 | 0x66)));
                }
                for (i, text) in rows.into_iter().enumerate() {
                    let y = metrics.origin + i as f64 * STEP;
                    let active = i + metrics.first == cursor;
                    if active {
                        w.paint_quad(fill(block(y, STEP), rgba(0xf47d363d)));
                    }
                    if text.is_empty() {
                        continue;
                    }
                    let run = TextRun {
                        len: text.len(),
                        font: font(chrome::typeface(Default::default(), cx)),
                        color: rgb(if active { ink } else { muted }).into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let shaped = w
                        .text_system()
                        .shape_line(text.into(), px(3.), &[run], None);
                    let _ = shaped.paint(
                        point(x + px(4.), px(y as f32)),
                        px(STEP as f32),
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
            },
        )
        .size_full();
        let header = div()
            .flex()
            .items_center()
            .px_2()
            .h(px(29.))
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(i18n::labels(self.settings.prefs.turkish)("Document Map")),
            )
            .child(
                div()
                    .id("close-document-map")
                    .role(Role::Button)
                    .aria_label(i18n::labels(self.settings.prefs.turkish)(
                        "Close Document Map",
                    ))
                    .cursor_pointer()
                    .px_1()
                    .rounded_sm()
                    .hover(move |d| d.bg(rgb(line)))
                    .child("×")
                    .on_click(cx.listener(|p, _, w, cx| p.toggle_map(w, cx))),
            );
        let body = div()
            .id("document-map")
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .cursor_pointer()
            .child(strip)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|p, ev: &MouseDownEvent, w, cx| {
                    w.prevent_default();
                    if let Some(map) = p.map.as_mut()
                        && let Some(l) = map.layout.get()
                    {
                        let y = pixels(ev.position.y);
                        let top = l.click(y);
                        map.drag = Some((y, top));
                        p.scroll_map(l, top, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|p, ev: &MouseMoveEvent, _, cx| {
                if ev.dragging()
                    && let Some(map) = &p.map
                    && let Some((y, top)) = map.drag
                    && let Some(l) = map.layout.get()
                {
                    p.scroll_map(l, l.drag(top, pixels(ev.position.y) - y), cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|p, _, _, _| {
                    if let Some(map) = &mut p.map {
                        map.drag = None
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|p, _, _, _| {
                    if let Some(map) = &mut p.map {
                        map.drag = None
                    }
                }),
            )
            .on_scroll(cx.listener(|p, ev: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let delta = pixels(ev.delta.pixel_delta(px(18.)).y);
                p.tabs[p.active]
                    .editor
                    .update(cx, |s, cx| s.scroll_by_y_f64(delta, cx));
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(150.).min(chrome::viewport(w).width * 0.23))
                .bg(rgb(bg))
                .border_l_1()
                .border_color(rgb(line))
                .child(header)
                .child(body)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;
    #[test]
    fn short_map_ignores_blank_space_and_keeps_drag_offset() {
        let short = Layout::new(8, 400., 300., 15., 0., 30.);
        assert_eq!(short.click(390.), 0.);
        let m = Layout::new(80, 400., 300., 15., 150., 30.);
        assert_eq!(m.marker(), 70.);
        assert_eq!(m.click(72.), 10.);
        assert_eq!(m.drag(m.click(72.), 40.), 20.);
        assert_eq!(m.click(230.), 40.);
        assert_eq!(m.click(400.), 60.);
    }
    #[test]
    fn long_map_tracks_a_bounded_window_through_the_last_row() {
        let m = Layout::new(100_000, 400., 300., 15., 15. * 49_990., 30.);
        assert_eq!((m.first, m.last), (49_950, 50_050));
        assert_eq!(m.click(30.), 49_940.);
        assert_eq!(m.drag(m.top, -160.), 0.);
        let end = m.drag(m.top, 160.);
        assert_eq!(end, 99_980.);
        let bottom = Layout::new(100_000, 400., 300., 15., 15. * end, 30.);
        assert_eq!((bottom.first, bottom.last), (99_900, 100_000));
        assert_eq!(bottom.marker(), 350.);
    }
}
