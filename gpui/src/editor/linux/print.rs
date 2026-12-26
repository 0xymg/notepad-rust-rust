//! PDF export and printing. The pages look like the ones of the Mac, which Core Text
//! lays out in mac/DocumentActions.m.
use super::*;
use cosmic_text::{
    Attrs, AttrsList, BufferLine, Ellipsize, Family, FontSystem, Hinting, LayoutGlyph, LayoutLine,
    LineEnding, Shaping, Wrap, fontdb::Weight,
};
use file_actions::PrintRun;
use rspad::recovery::preferences::{PrintField, PrintSettings};
use std::{borrow::Cow, io, ops::Range, path::Path};

mod pdf;
use pdf::{Canvas, File, Glyphs, utf16};

/// The choices for the text in the order of the settings.
pub(in crate::editor) const FONTS: [&str; 4] = [
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "DejaVu Sans",
];
const MM: f32 = 72. / 25.4;
// Space for the line numbers, in points like all other sizes.
const GUTTER: f32 = 54.;
const GAP: f32 = 7.;
const LABEL: f32 = 8.;
const TAB: u16 = 4;
// Longer lines are laid out in parts of this many bytes.
const PART: usize = 16 * 1024;

#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// Blanks of the same length for what cannot be drawn, so that all offsets stay valid.
fn printable(text: &str) -> Cow<'_, str> {
    let odd = |c: char| c != '\t' && (c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'));
    if !text.contains(odd) {
        return text.into();
    }
    let blank = |c: char| match c.len_utf8() {
        1 => ' ',
        2 => '\u{a0}',
        _ => '\u{2002}',
    };
    text.chars()
        .map(|c| if odd(c) { blank(c) } else { c })
        .collect()
}

/// The colors by byte offsets. The highlighter counts in UTF-16.
fn colors(text: &str, runs: &[PrintRun]) -> Vec<(Range<usize>, u32)> {
    let mut chars = text.char_indices();
    let mut units = 0;
    let mut offset = |wanted: u32| {
        while units < wanted {
            match chars.next() {
                Some((_, c)) => units += c.len_utf16() as u32,
                None => break,
            }
        }
        chars.offset()
    };
    runs.iter()
        .map(|run| {
            let start = offset(run.start);
            (start..offset(run.start + run.length), run.rgb)
        })
        .collect()
}

/// Expand once, so that braces in a file name stay as they are.
fn expand(pattern: &str, tokens: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (skipped, value) = tokens
            .iter()
            .find(|(name, _)| rest.starts_with(name))
            .map_or((1, "{"), |(name, value)| (name.len(), *value));
        out.push_str(value);
        rest = &rest[skipped..];
    }
    out + rest
}

/// Text of one size on its way to the page.
struct Writer {
    system: FontSystem,
    glyphs: Glyphs,
    families: [String; 2],
}

impl Writer {
    fn new(font: u8) -> Option<Self> {
        let system = FontSystem::new();
        let family = |wanted: usize| {
            let faces = || system.db().faces();
            let has = |name: &&str| faces().any(|f| f.families.iter().any(|(n, _)| n == name));
            let known = FONTS[wanted..].iter().chain(&FONTS).find(|name| has(name));
            known.map(|name| name.to_string()).or_else(|| {
                let any = faces().find(|f| f.monospaced).or_else(|| faces().next())?;
                Some(any.families.first()?.0.clone())
            })
        };
        let families = [family(font.into())?, family(0)?];
        Some(Self {
            system,
            glyphs: Glyphs::new(),
            families,
        })
    }

    /// Lay out one line of the document, or a label.
    fn line(&self, text: &str, label: bool) -> BufferLine {
        let family = Family::Name(&self.families[usize::from(label)]);
        let style = AttrsList::new(&Attrs::new().family(family).weight(Weight::NORMAL));
        BufferLine::new(printable(text), LineEnding::None, style, Shaping::Advanced)
    }

    /// The part above the baseline, the part below it and the space between lines.
    fn metrics(&mut self, size: f32) -> Option<[f32; 3]> {
        let mut line = self.line("x", false);
        let rows = self.rows(&mut line, size, None);
        let glyph = rows.first()?.glyphs.first()?.clone();
        let font = self.system.get_font(glyph.font_id, glyph.font_weight)?;
        let metrics = font.metrics();
        let scale = size / f32::from(metrics.units_per_em.max(1));
        Some([metrics.ascent, -metrics.descent, metrics.leading].map(|v| v * scale))
    }

    fn rows<'a>(
        &mut self,
        line: &'a mut BufferLine,
        size: f32,
        width: Option<f32>,
    ) -> &'a [LayoutLine] {
        let wrap = width.map_or(Wrap::None, |_| Wrap::WordOrGlyph);
        line.layout(
            &mut self.system,
            size,
            width,
            wrap,
            Ellipsize::None,
            None,
            TAB,
            Hinting::Disabled,
        )
    }

    /// Draw laid out glyphs from this place on, counted from the bottom left.
    fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        glyphs: &[LayoutGlyph],
        (left, base): (f32, f32),
        color: impl Fn(usize) -> u32,
    ) {
        canvas.lift();
        for cluster in glyphs.chunk_by(|a, b| (a.start, a.end) == (b.start, b.end)) {
            let source = &text[cluster[0].start..cluster[0].end];
            if source == "\t" {
                continue;
            }
            let joined = cluster.len() > 1;
            if joined {
                canvas.begin_cluster(source);
            }
            let color = color(cluster[0].start);
            for glyph in cluster {
                let own = if joined { "" } else { source };
                let drawing = self.glyphs.find(&mut self.system, glyph, own);
                let size = glyph.font_size;
                let x = left + glyph.x + size * glyph.x_offset;
                let y = base - glyph.y + size * glyph.y_offset;
                canvas.glyph(drawing, size, color, (x, y));
            }
            if joined {
                canvas.end_cluster();
            }
        }
    }

    /// Draw a label in this space, without its middle when it is too long.
    fn label(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        (x, y): (f32, f32),
        width: f32,
        align: f32,
    ) {
        let chars: Vec<_> = text.chars().collect();
        let shortened = |kept: usize| -> String {
            let (head, tail) = (kept.div_ceil(2), chars.len() - kept / 2);
            let parts = [&chars[..head], &['…'], &chars[tail..]];
            parts.into_iter().flatten().collect()
        };
        let mut wide = |text: &str| {
            let mut line = self.line(text, true);
            self.rows(&mut line, LABEL, None)
                .iter()
                .any(|row| row.w > width)
        };
        let mut text = text.to_owned();
        if wide(&text) {
            // The longest text that fits. Nothing at all fits only in no space.
            let (mut fits, mut many) = (0, chars.len());
            while many - fits > 1 {
                let middle = fits.midpoint(many);
                if wide(&shortened(middle)) {
                    many = middle;
                } else {
                    fits = middle;
                }
            }
            text = shortened(fits);
        }
        let mut line = self.line(&text, true);
        let drawn = line.text().to_owned();
        for row in self.rows(&mut line, LABEL, None) {
            let start = (x + (width - row.w) * align, y);
            self.draw(canvas, &drawn, &row.glyphs, start, |_| 0);
        }
    }
}

/// The pages while they are filled.
struct Pages {
    writer: Writer,
    file: File,
    done: Vec<usize>,
    canvas: Canvas,
    body: Area,
    paper: u32,
    size: f32,
    metrics: [f32; 3],
    // The rest of the page, and whether text is on it.
    y: f32,
    used: bool,
    // A form feed ended this page. The next one starts with the next text.
    broken: bool,
}

impl Pages {
    fn start(&mut self) {
        let Area {
            x,
            y,
            width,
            height,
        } = self.body;
        self.y = y + height;
        self.used = false;
        if self.paper != 0xffffff {
            self.canvas.fill(self.paper, [x, y, width, height]);
        }
    }

    fn finish(&mut self) -> io::Result<()> {
        let page = std::mem::take(&mut self.canvas).finish();
        self.done.push(self.file.stream("", page.as_bytes())?);
        Ok(())
    }

    fn next(&mut self) -> io::Result<()> {
        self.finish()?;
        self.start();
        Ok(())
    }

    fn form_feed(&mut self) -> io::Result<()> {
        if std::mem::replace(&mut self.broken, true) {
            self.next()?;
        }
        Ok(())
    }

    /// Text without line ends. Its number stands beside the first row.
    fn paragraph(
        &mut self,
        text: &str,
        mut number: Option<usize>,
        color: impl Fn(usize) -> u32,
    ) -> io::Result<()> {
        if std::mem::take(&mut self.broken) {
            self.next()?;
        }
        let mut start = 0;
        loop {
            let rest = &text[start..];
            let part = &rest[..rest.floor_char_boundary(PART)];
            let mut line = self.writer.line(part, false);
            let rows = self
                .writer
                .rows(&mut line, self.size, Some(self.body.width));
            // The last row of a part may go on in the next one.
            let whole = part.len() == rest.len();
            let kept = if whole {
                rows.len()
            } else {
                rows.len().max(2) - 1
            };
            let drawn = printable(part);
            for row in &rows[..kept.min(rows.len())] {
                self.row(row, &drawn, number.take(), |at| color(start + at))?;
            }
            if whole {
                return Ok(());
            }
            let next = rows
                .get(kept)
                .and_then(|row| row.glyphs.iter().map(|g| g.start).min());
            start += next.filter(|next| *next > 0).unwrap_or(part.len());
        }
    }

    fn row(
        &mut self,
        row: &LayoutLine,
        text: &str,
        number: Option<usize>,
        color: impl Fn(usize) -> u32,
    ) -> io::Result<()> {
        let [ascent, descent, leading] = self.metrics;
        // Other fonts may need more space than the one of the document.
        let (ascent, descent) = (ascent.max(row.max_ascent), descent.max(row.max_descent));
        if self.used && self.y - ascent - descent < self.body.y {
            self.next()?;
        }
        self.used = true;
        let base = self.y - ascent;
        self.y = base - descent - leading;
        if let Some(number) = number {
            let start = (self.body.x - GUTTER, base);
            let width = GUTTER - GAP;
            self.writer
                .label(&mut self.canvas, &number.to_string(), start, width, 1.);
        }
        let start = (self.body.x, base);
        self.writer
            .draw(&mut self.canvas, text, &row.glyphs, start, color);
        Ok(())
    }
}

pub(in crate::editor) fn pdf(
    text: &str,
    path: &str,
    settings: PrintSettings,
    palette: (u32, u32),
    templates: &[String; 6],
    runs: &[PrintRun],
) -> Result<Vec<u8>, String> {
    let failed = || "Could not lay out the document".to_string();
    let options = settings.render_options(palette.0, palette.1);
    let color = |at: usize| u32::from_be_bytes([0, options[at], options[at + 1], options[at + 2]]);
    let (ink, paper) = (color(15), color(18));
    let mut size = if settings.letter {
        (612., 792.)
    } else {
        (595.28, 841.89)
    };
    if settings.landscape {
        size = (size.1, size.0);
    }
    let [left, right, top, bottom] = settings.margins.map(|mm| f32::from(mm) * MM);
    let area = Area {
        x: left,
        y: bottom,
        width: size.0 - left - right,
        height: size.1 - top - bottom,
    };
    let gutter = if settings.line_numbers { GUTTER } else { 0. };
    let mut writer = Writer::new(settings.font.min(3)).ok_or_else(failed)?;
    let font_size = f32::from(settings.font_size);
    let mut pages = Pages {
        metrics: writer.metrics(font_size).ok_or_else(failed)?,
        writer,
        file: File::new(),
        done: vec![],
        canvas: Canvas::default(),
        body: Area {
            x: area.x + gutter,
            width: area.width - gutter,
            ..area
        },
        paper,
        size: font_size,
        y: 0.,
        used: false,
        broken: false,
    };
    pages.start();
    write_text(&mut pages, text, &settings, &colors(text, runs), ink)
        .and_then(|()| pages.finish())
        .and_then(|()| finish(pages, path, &settings, templates, area, size))
        .map_err(|_| failed())
}

fn write_text(
    pages: &mut Pages,
    text: &str,
    settings: &PrintSettings,
    colors: &[(Range<usize>, u32)],
    ink: u32,
) -> io::Result<()> {
    let color = |at: usize| {
        let next = colors.partition_point(|(range, _)| range.end <= at);
        let own = colors.get(next).filter(|(range, _)| range.start <= at);
        own.map_or(ink, |(_, color)| *color)
    };
    let (mut start, mut line) = (0, 1);
    while start < text.len() {
        let rest = &text[start..];
        let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
        let (mut parts, mut from) = (vec![], 0);
        if settings.form_feed {
            for (at, _) in rest[..end].match_indices('\x0c') {
                parts.push(from..at);
                from = at + 1;
            }
        }
        parts.push(from..end);
        let mut number = settings.line_numbers.then_some(line);
        let last = parts.len() - 1;
        for (i, part) in parts.into_iter().enumerate() {
            // The end of a line right after a form feed belongs to that.
            if !part.is_empty() || last == 0 {
                let begin = start + part.start;
                pages.paragraph(&rest[part], number.take(), |at| color(begin + at))?;
            }
            if i < last {
                pages.form_feed()?;
            }
        }
        line += 1;
        let pair = rest[end..].starts_with("\r\n");
        start += end + 1 + usize::from(pair);
    }
    Ok(())
}

// The header, the footer and what holds the pages together. Only now their number is known.
fn finish(
    pages: Pages,
    path: &str,
    settings: &PrintSettings,
    templates: &[String; 6],
    area: Area,
    size: (f32, f32),
) -> io::Result<Vec<u8>> {
    let Pages {
        mut writer,
        mut file,
        done,
        ..
    } = pages;
    let name = Path::new(path).file_name().unwrap_or_default();
    let name = name.to_string_lossy();
    let (date, time) = date::now(false).unwrap_or_default();
    let count = done.len().to_string();
    let (tree, resources) = (file.reserve(), file.reserve());
    let mut kids = String::new();
    for (page, body) in done.into_iter().enumerate() {
        let page = (page + 1).to_string();
        let mut canvas = Canvas::default();
        let header = area.y + area.height + f32::from(settings.margins[2]) * MM / 2. - 3.;
        let rows = [(0, header), (3, area.y / 2. - 3.)];
        for (first, y) in rows {
            let fields = &settings.fields[first..first + 3];
            let used = fields.iter().filter(|f| **f != PrintField::Blank).count();
            let shares = match used {
                0 => continue,
                1 => 1.,
                _ if fields[1] != PrintField::Blank => 3.,
                _ => 2.,
            };
            let width = area.width / shares;
            for (i, field) in fields.iter().enumerate() {
                let text = match field {
                    PrintField::Blank => continue,
                    PrintField::Filename => name.to_string(),
                    PrintField::Path => path.into(),
                    PrintField::Date => date.clone(),
                    PrintField::Time => time.clone(),
                    PrintField::Page => page.clone(),
                    PrintField::PageOf => format!("{page} / {count}"),
                    PrintField::Count => count.clone(),
                    PrintField::Custom => expand(
                        &templates[first + i],
                        &[
                            ("{file}", &name),
                            ("{path}", path),
                            ("{date}", &date),
                            ("{time}", &time),
                            ("{page}", &page),
                            ("{pages}", &count),
                        ],
                    ),
                };
                let align = i as f32 / 2.;
                let x = area.x + (area.width - width) * align;
                writer.label(&mut canvas, &text, (x, y), width, align);
            }
        }
        let mut contents = format!("{body} 0 R");
        if !canvas.is_empty() {
            let labels = file.stream("", canvas.finish().as_bytes())?;
            contents += &format!(" {labels} 0 R");
        }
        let id = file.reserve();
        file.object(
            id,
            &format!("<</Type/Page/Parent {tree} 0 R/Contents[{contents}]>>"),
        );
        kids += &format!("{id} 0 R ");
    }
    let fonts = writer.glyphs.write(&mut file)?;
    file.object(resources, &format!("<</Font{fonts}>>"));
    // All pages inherit their size and resources from here.
    file.object(
        tree,
        &format!(
            "<</Type/Pages/Count {count}/Kids[{kids}]/MediaBox[0 0 {} {}]/Resources {resources} 0 R>>",
            size.0, size.1
        ),
    );
    let (root, info) = (file.reserve(), file.reserve());
    file.object(root, &format!("<</Type/Catalog/Pages {tree} 0 R>>"));
    file.object(
        info,
        &format!("<</Title<FEFF{}>/Producer(NotepadRR)>>", utf16(&name)),
    );
    Ok(file.finish(root, info))
}

/// Hand a PDF to the default printer, or to the print dialog of the desktop.
pub(in crate::editor) fn print(
    data: Vec<u8>,
    title: String,
    direct: bool,
    w: &mut Window,
    cx: &mut App,
) {
    let answer = cx.background_spawn(async move {
        if direct {
            spool(&data, &title).map_err(|_| "Could not start printing. Check the default printer.")
        } else {
            show_dialog(&data, &title)
                .await
                .map_err(|_| "Could not open the print panel.")
        }
    });
    w.spawn(cx, async move |cx| {
        if let Err(error) = answer.await {
            let _ = cx.update(|w, cx| {
                let title = "Document output failed";
                let _reply = w.prompt(PromptLevel::Warning, title, Some(error), &["OK"], cx);
            });
        }
    })
    .detach();
}

fn spool(data: &[u8], title: &str) -> io::Result<()> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut printer = Command::new("lp")
        .args(["-s", "-t", title])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let sent = printer
        .stdin
        .take()
        .map_or(Ok(()), |mut input| input.write_all(data));
    let done = printer.wait()?;
    sent?;
    if done.success() {
        Ok(())
    } else {
        Err(io::Error::other("No printer"))
    }
}

async fn show_dialog(data: &[u8], title: &str) -> Result<()> {
    use ashpd::desktop::print::{PrintOptions, PrintProxy};
    use std::{
        io::{Seek, Write},
        os::fd::FromRawFd,
    };
    // SAFETY: the name ends with a zero and the new descriptor belongs to the file alone.
    let mut file = unsafe {
        let fd = libc::memfd_create(c"NotepadRR.pdf".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        std::fs::File::from_raw_fd(fd)
    };
    file.write_all(data)?;
    file.rewind()?;
    let portal = PrintProxy::new().await?;
    let request = portal
        .print(None, title, &file, PrintOptions::default())
        .await;
    match request.and_then(|request| request.response()) {
        // The dialog was closed. Not every desktop calls that cancelled.
        Err(ashpd::Error::Response(_)) => Ok(()),
        done => Ok(done?),
    }
}

#[cfg(test)]
mod tests {
    use super::{PrintField, PrintRun, PrintSettings, expand, printable};
    use std::{collections::HashMap, io::Read};

    /// Reads back what this writer writes.
    struct Reader {
        objects: Vec<Vec<u8>>,
        fonts: Vec<HashMap<u8, String>>,
        pages: Vec<Vec<String>>,
    }

    impl Reader {
        fn new(data: &[u8]) -> Self {
            assert!(data.starts_with(b"%PDF-1.5\n") && data.ends_with(b"%%EOF\n"));
            let text = String::from_utf8_lossy(&data[data.len() - 30..]).into_owned();
            let start: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
            let table = std::str::from_utf8(&data[start..]).unwrap();
            let offsets = table.lines().skip(3).map_while(|line| {
                let (offset, _) = line.split_once(" 00000 n ")?;
                Some(offset.parse::<usize>().unwrap())
            });
            let mut objects = vec![];
            for (i, offset) in offsets.enumerate() {
                let head = format!("{} 0 obj\n", i + 1);
                assert!(data[offset..].starts_with(head.as_bytes()), "object {i}");
                let rest = &data[offset + head.len()..];
                let end = rest.windows(7).position(|w| w == b"\nendobj").unwrap();
                objects.push(rest[..end].to_vec());
            }
            let mut reader = Self {
                objects,
                fonts: vec![],
                pages: vec![],
            };
            let all: Vec<_> = (1..=reader.objects.len()).map(|n| reader.text(n)).collect();
            let resources = all.iter().find(|o| o.starts_with("<</Font<<")).unwrap();
            for id in references(resources) {
                let font = reader.text(id);
                assert!(font.contains("/Subtype/Type3"));
                let map = font.split_once("/ToUnicode ").unwrap().1;
                let map = reader.text(references(map)[0]);
                let codes = map.lines().filter_map(|line| {
                    let (code, text) = line
                        .strip_prefix('<')?
                        .strip_suffix('>')?
                        .split_once("><")?;
                    if text.len() % 4 != 0 {
                        return None; // The range of all codes.
                    }
                    let units: Vec<u16> = (0..text.len())
                        .step_by(4)
                        .map(|i| u16::from_str_radix(&text[i..i + 4], 16).unwrap())
                        .collect();
                    let code = u8::from_str_radix(code, 16).unwrap();
                    Some((code, String::from_utf16(&units).unwrap()))
                });
                reader.fonts.push(codes.collect());
            }
            for page in all.iter().filter(|o| o.starts_with("<</Type/Page/")) {
                let contents = page.split_once("/Contents[").unwrap().1;
                let pages = references(contents).into_iter().map(|n| reader.text(n));
                reader.pages.push(pages.collect());
            }
            reader
        }

        fn text(&self, id: usize) -> String {
            let object = &self.objects[id - 1];
            let Some(at) = object.windows(8).position(|w| w == b">>stream") else {
                return String::from_utf8_lossy(object).into_owned();
            };
            let data = &object[at + 9..object.len() - b"\nendstream".len()];
            let mut out = vec![];
            flate2::read::ZlibDecoder::new(data)
                .read_to_end(&mut out)
                .unwrap();
            String::from_utf8_lossy(&out).into_owned()
        }

        /// The rows of a page and their places. The second layer has the header and the footer.
        fn rows(&self, page: usize, layer: usize) -> Vec<(f32, f32, String)> {
            let mut rows: Vec<(f32, f32, String)> = vec![];
            let mut font = 0;
            let content = self.pages[page].get(layer).map_or("", |c| c.as_str());
            for line in content.lines() {
                let words: Vec<_> = line.split(' ').collect();
                if let [name, _, "Tf"] = words[..] {
                    font = name[2..].parse().unwrap();
                } else if let ["1", "0", "0", "1", x, y, "Tm"] = words[..] {
                    rows.push((x.parse().unwrap(), y.parse().unwrap(), String::new()));
                } else if line.ends_with("]TJ") {
                    for part in line.split('<').skip(1) {
                        let codes = part.split_once('>').unwrap().0;
                        for i in (0..codes.len()).step_by(2) {
                            let code = u8::from_str_radix(&codes[i..i + 2], 16).unwrap();
                            let text = self.fonts[font].get(&code);
                            let row = rows.last_mut().unwrap();
                            row.2.push_str(text.map_or("", |text| text));
                        }
                    }
                }
            }
            rows
        }

        fn lines(&self, page: usize) -> Vec<String> {
            let rows = self.rows(page, 0).into_iter();
            rows.map(|(_, _, text)| text).collect()
        }
    }

    fn references(text: &str) -> Vec<usize> {
        let words: Vec<_> = text.split([' ', '/', '[', ']', '<', '>']).collect();
        let found = words.windows(3).filter(|w| w[1] == "0" && w[2] == "R");
        found.map(|w| w[0].parse().unwrap()).collect()
    }

    fn pdf(text: &str, settings: PrintSettings, runs: &[PrintRun]) -> Reader {
        let templates = std::array::from_fn(|i| format!("{{file}} {i} {{page}}/{{pages}} {{x}}"));
        let path = "/private/notes {page}.txt";
        let data = super::pdf(text, path, settings, (0, 0xffffff), &templates, runs);
        Reader::new(&data.unwrap())
    }

    #[test]
    fn text_stays_readable_on_its_pages() {
        let plain = PrintSettings::default();
        let empty = pdf("", plain, &[]);
        assert_eq!((empty.pages.len(), empty.lines(0).len()), (1, 0));
        assert_eq!(empty.rows(0, 1)[0].2, "1");

        let text = "İstanbul, çığ ve şeker\r\nHello\t🦀\n\n<b>a\\)b</b>\rfi e\u{301}\u{1}.\n";
        let small = pdf(text, plain, &[]);
        assert_eq!(small.pages.len(), 1);
        let lines = small.lines(0);
        assert_eq!(lines[0], "İstanbul, çığ ve şeker");
        assert!(lines[1].starts_with("Hello") && lines[1].ends_with('🦀'));
        assert_eq!(lines[2], "<b>a\\)b</b>");
        assert!(lines[3].starts_with("fi "), "{:?}", lines[3]);

        let rows: String = (0..250).map(|i| format!("row-{i:03}-end\n")).collect();
        let many = pdf(&rows, plain, &[]);
        assert!(many.pages.len() > 1);
        let read: Vec<_> = (0..many.pages.len()).flat_map(|i| many.lines(i)).collect();
        assert_eq!(read, rows.lines().collect::<Vec<_>>());
        // The body ends above the lower margin and every page has its number.
        for (i, page) in many.pages.iter().enumerate() {
            assert!(!page.is_empty());
            let lowest = many.rows(i, 0).iter().fold(f32::MAX, |y, row| y.min(row.1));
            assert!(lowest > 17. * super::MM, "page {i}: {lowest}");
            assert_eq!(many.rows(i, 1)[0].2, (i + 1).to_string());
        }
    }

    #[test]
    fn long_lines_wrap_without_a_loss() {
        // More than two parts, with blanks where a row may end.
        let words: String = (0..9000).map(|i| format!("w{i} ")).collect();
        let solid = "x".repeat(20_000);
        let reader = pdf(
            &format!("{words}\n{solid}\nEND"),
            PrintSettings::default(),
            &[],
        );
        let read: String = (0..reader.pages.len())
            .flat_map(|i| reader.lines(i))
            .collect();
        let squeezed = |text: &str| text.replace(' ', "");
        assert_eq!(squeezed(&read), squeezed(&format!("{words}{solid}END")));
    }

    #[test]
    fn settings_shape_the_page() {
        let settings = PrintSettings {
            letter: true,
            landscape: true,
            line_numbers: true,
            form_feed: true,
            fields: [
                PrintField::Filename,
                PrintField::Blank,
                PrintField::PageOf,
                PrintField::Blank,
                PrintField::Custom,
                PrintField::Blank,
            ],
            ..Default::default()
        };
        let runs = [PrintRun {
            start: 3,
            length: 2,
            rgb: 0xff0000,
        }];
        let reader = pdf("🦀 red\n\u{c}\nnext\u{c}\u{c}last\u{c}", settings, &runs);
        // A form feed ends a page, but there is none after the last text.
        assert_eq!(reader.pages.len(), 4);
        let texts = |page: usize| -> Vec<_> {
            let rows = reader.rows(page, 0).into_iter();
            rows.map(|(_, _, text)| text).collect()
        };
        // The number of the line in the document, then its text.
        assert_eq!(texts(0), ["1", "🦀 red"]);
        assert_eq!(texts(1), ["3", "next"]);
        assert!(texts(2).is_empty());
        assert_eq!(texts(3), ["last"]);
        assert!(reader.pages[0][0].contains("1 0 0 rg"));
        let labels: Vec<_> = reader.rows(1, 1).into_iter().map(|row| row.2).collect();
        assert_eq!(
            labels,
            ["notes {page}.txt", "2 / 4", "notes {page}.txt 4 2/4 {x}"]
        );
        let sizes = (1..=reader.objects.len()).map(|n| reader.text(n));
        assert!(sizes.into_iter().any(|o| o.contains("[0 0 792 612]")));
    }

    #[test]
    fn long_labels_lose_their_middle() {
        let settings = PrintSettings {
            fields: [PrintField::Path; 6],
            ..Default::default()
        };
        let path = format!("/first/{}/last.txt", "folder/".repeat(60));
        let data = super::pdf(
            "a",
            &path,
            settings,
            (0, 0xffffff),
            &Default::default(),
            &[],
        );
        let reader = Reader::new(&data.unwrap());
        let labels = reader.rows(0, 1);
        assert_eq!(labels.len(), 6);
        for (_, _, label) in labels {
            let (head, tail) = label.split_once('…').expect("a shortened path");
            assert!(path.starts_with(head) && path.ends_with(tail));
            assert!(head.len().abs_diff(tail.len()) < 2 && head.len() > 8);
        }
    }

    #[test]
    fn replacements_keep_every_offset() {
        let text = "a\u{1}\u{85}\u{2028}\tb";
        assert_eq!(printable(text), "a \u{a0}\u{2002}\tb");
        assert_eq!(printable(text).len(), text.len());
        let tokens = [("{file}", "{page}"), ("{page}", "7")];
        assert_eq!(expand("{file}{page}{{x}", &tokens), "{page}7{{x}");
    }
}
