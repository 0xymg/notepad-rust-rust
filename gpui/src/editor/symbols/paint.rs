//! Injected alongside GPUI's input element by scripts/gpui-views.py.
//! Symbols are painted after the original glyphs. They are never inserted
//! into the rope, grapheme positions, search highlights or IME text.
use super::*;
use std::collections::BTreeMap;

#[path = "nrr_markers.rs"]
mod markers;

pub(super) fn margin(mask: u8) -> Pixels {
    if mask & markers::EOL != 0 {
        px(32.)
    } else if mask & markers::WRAP != 0 {
        px(15.)
    } else {
        RIGHT_MARGIN
    }
}

/// Glyphs are shared by all visible rows of a frame. Only requested symbols
/// are shaped, including when a single logical line covers many viewports.
pub(super) struct Painter {
    mask: u8,
    classic: bool,
    rows: usize,
    color: Hsla,
    glyphs: BTreeMap<&'static str, ShapedLine>,
}

impl Painter {
    pub(super) fn new(mask: u8, classic: bool, rows: usize, color: Hsla) -> Self {
        Self {
            mask,
            classic,
            rows,
            color,
            glyphs: BTreeMap::new(),
        }
    }

    fn glyph(&mut self, label: &'static str, window: &Window) -> &ShapedLine {
        self.glyphs.entry(label).or_insert_with(|| {
            let style = window.text_style();
            let size = (style.font_size.to_pixels(window.rem_size()) * 0.75).clamp(px(8.), px(11.));
            window.text_system().shape_line(
                SharedString::new_static(label),
                size,
                &[TextRun {
                    color: self.color,
                    ..style.to_run(label.len())
                }],
                None,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &mut self,
        line: &LineLayout,
        row: usize,
        origin: Point<Pixels>,
        height: Pixels,
        width: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        let clip = window.content_mask().bounds;
        let has_end = row + 1 < self.rows;
        let color = self.color;
        for (ix, part) in line.wrapped_lines.iter().enumerate() {
            let y = origin.y + ix * height;
            if y >= clip.bottom() {
                break;
            }
            if y + height <= clip.top() || (part.text.is_empty() && part.len > 0) {
                continue;
            }
            let x = origin.x + line.row_x(ix, width);
            let wrapped = ix + 1 < line.wrapped_lines.len();
            let crlf = has_end && !wrapped && part.text.ends_with('\r');
            if let Some(label) = markers::end(self.mask, wrapped, has_end, crlf, self.classic) {
                let glyph = self.glyph(label, window);
                let left = if line.align == TextAlign::Right {
                    x - glyph.width - px(3.)
                } else {
                    x + part.width + px(3.)
                };
                if left < clip.right() && left + glyph.width > clip.left() {
                    let at = point(left, y);
                    if !wrapped {
                        let badge = Bounds::new(
                            point(left - px(2.), y + px(2.)),
                            size(glyph.width + px(4.), height - px(4.)),
                        );
                        window.paint_quad(fill(badge, color.opacity(0.13)).corner_radii(px(2.)));
                    }
                    let _ = glyph.paint(at, height, TextAlign::Left, None, window, cx);
                }
            }

            // Restrict scans on unwrapped long lines to the shaped viewport.
            if self.mask & markers::ALL == 0 {
                continue;
            }
            let ranges = if part.is_windowed() {
                part.shaped_ranges()
            } else {
                vec![0..part.text.len()]
            };
            for range in ranges {
                for (offset, ch) in part.text[range.clone()].char_indices() {
                    let Some(label) = markers::interior(self.mask, ch) else {
                        continue;
                    };
                    let start = range.start + offset;
                    if crlf && start + 1 == part.text.len() {
                        continue;
                    }
                    let (a, b) = part.x_range_for_chars(start..start + ch.len_utf8());
                    let left = x + a.min(b);
                    let right = x + a.max(b);
                    if left > clip.right() || right < clip.left() {
                        continue;
                    }
                    let glyph = self.glyph(label, window);
                    let at = if right - left >= glyph.width - px(1.) {
                        point((left + right - glyph.width).half(), y)
                    } else {
                        // Zero-width format marks have no cell. Draw a small
                        // baseline marker at their actual insertion point.
                        let mark = Bounds::new(
                            point(left - px(1.5), y + height - px(3.)),
                            size(px(3.), px(3.)),
                        );
                        window.paint_quad(fill(mark, color).corner_radii(px(1.5)));
                        continue;
                    };
                    let _ = glyph.paint(at, height, TextAlign::Left, None, window, cx);
                }
            }
        }
    }
}
