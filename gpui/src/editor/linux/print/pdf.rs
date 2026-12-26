//! A small writer of PDF files for text that is laid out already. Every glyph in use
//! becomes a drawing of its own, a Type 3 font. So the file needs no installed font and
//! contains no unused characters. Its text can still be searched and copied.
use cosmic_text::{
    CacheKey, CacheKeyFlags, Command, FontSystem, LayoutGlyph, SwashCache, SwashContent, fontdb::ID,
};
use flate2::{Compression, write::ZlibEncoder};
use std::{
    collections::HashMap,
    fmt::Write as _,
    io::{self, Write as _},
};

// Glyphs are drawn in thousandths of the text size.
const UNITS: f32 = 1000.;
// Emoji are pictures of this height.
const PICTURE: f32 = 128.;
// As many codes as one byte has.
const FONT: usize = 256;

/// The objects of the file, one after the other.
pub(super) struct File {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl File {
    pub(super) fn new() -> Self {
        // The bytes in the second line tell other programs that this is not a text file.
        Self {
            out: b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec(),
            offsets: vec![],
        }
    }

    /// The number of an object that follows later.
    pub(super) fn reserve(&mut self) -> usize {
        self.offsets.push(0);
        self.offsets.len()
    }

    pub(super) fn object(&mut self, id: usize, value: &str) {
        self.offsets[id - 1] = self.out.len();
        self.out
            .extend(format!("{id} 0 obj\n{value}\nendobj\n").as_bytes());
    }

    pub(super) fn stream(&mut self, entries: &str, data: &[u8]) -> io::Result<usize> {
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
        packed.write_all(data)?;
        let data = packed.finish()?;
        let id = self.reserve();
        self.offsets[id - 1] = self.out.len();
        write!(
            self.out,
            "{id} 0 obj\n<<{entries}/Filter/FlateDecode/Length {}>>stream\n",
            data.len()
        )?;
        self.out.extend(data);
        self.out.extend(b"\nendstream\nendobj\n");
        Ok(id)
    }

    pub(super) fn finish(mut self, root: usize, info: usize) -> Vec<u8> {
        let start = self.out.len();
        let size = self.offsets.len() + 1;
        let mut end = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for offset in &self.offsets {
            let _ = writeln!(end, "{offset:010} 00000 n ");
        }
        let _ = write!(
            end,
            "trailer\n<</Size {size}/Root {root} 0 R/Info {info} 0 R>>\nstartxref\n{start}\n%%EOF\n"
        );
        self.out.extend(end.as_bytes());
        self.out
    }
}

/// UTF-16 in the form that dictionaries and character maps take.
pub(super) fn utf16(text: &str) -> String {
    text.encode_utf16().fold(String::new(), |mut out, unit| {
        let _ = write!(out, "{unit:04X}");
        out
    })
}

fn number(value: f32) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.into()
}

struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

type Numbers = Vec<(Box<str>, usize)>;

struct Drawing {
    width: f32,
    // What follows the width. A picture is named at the end.
    commands: String,
    picture: Option<Picture>,
    text: Box<str>,
}

/// The glyphs in use. Their numbers are the order in which they were met.
pub(super) struct Glyphs {
    cache: SwashCache,
    // Font, weight and glyph, then the number for each text that it stands for.
    known: HashMap<(ID, u16, u16), Numbers>,
    drawings: Vec<Drawing>,
}

impl Glyphs {
    pub(super) fn new() -> Self {
        Self {
            cache: SwashCache::new(),
            known: HashMap::new(),
            drawings: vec![],
        }
    }

    /// The number of a glyph that stands for this text, and its width.
    pub(super) fn find(
        &mut self,
        system: &mut FontSystem,
        glyph: &LayoutGlyph,
        text: &str,
    ) -> (usize, f32) {
        let key = (glyph.font_id, glyph.glyph_id, glyph.font_weight.0);
        let known = self.known.get(&key);
        if let Some((_, n)) = known.and_then(|all| all.iter().find(|(t, _)| **t == *text)) {
            return (*n, self.drawings[*n].width);
        }
        let (commands, picture) = self.draw(system, glyph);
        let width = glyph.w / glyph.font_size * UNITS;
        let n = self.drawings.len();
        self.drawings.push(Drawing {
            width,
            commands,
            picture,
            text: text.into(),
        });
        self.known.entry(key).or_default().push((text.into(), n));
        (n, width)
    }

    fn draw(&mut self, system: &mut FontSystem, glyph: &LayoutGlyph) -> (String, Option<Picture>) {
        let key = |size| {
            let flags = glyph.cache_key_flags | CacheKeyFlags::DISABLE_HINTING;
            let (id, weight) = (glyph.font_id, glyph.font_weight);
            CacheKey::new(id, glyph.glyph_id, size, (0., 0.), weight, flags).0
        };
        let colored = system
            .get_font(glyph.font_id, glyph.font_weight)
            .is_some_and(|font| {
                [*b"COLR", *b"CBDT", *b"sbix"]
                    .iter()
                    .any(|tag| font.as_swash().table(u32::from_be_bytes(*tag)).is_some())
            });
        if colored
            && let Some(image) = self.cache.get_image_uncached(system, key(PICTURE))
            && image.content == SwashContent::Color
            && image.placement.width > 0
            && image.placement.height > 0
        {
            let place = image.placement;
            let [x, y, w, h] = [
                place.left as f32,
                (place.top - place.height as i32) as f32,
                place.width as f32,
                place.height as f32,
            ]
            .map(|v| number(v * UNITS / PICTURE));
            let picture = Picture {
                width: place.width,
                height: place.height,
                pixels: image.data,
            };
            return (format!("d0\n{w} 0 0 {h} {x} {y} cm"), Some(picture));
        }
        let path = self.cache.get_outline_commands_uncached(system, key(UNITS));
        (outline(path.as_deref().unwrap_or_default()), None)
    }

    /// The fonts for the resources of the pages.
    pub(super) fn write(&self, file: &mut File) -> io::Result<String> {
        let mut fonts = String::from("<<");
        for (n, drawings) in self.drawings.chunks(FONT).enumerate() {
            let id = write_font(drawings, file)?;
            let _ = write!(fonts, "/F{n} {id} 0 R");
        }
        Ok(fonts + ">>")
    }
}

// The box around the glyph comes first, because readers may cut off what is outside of it.
fn outline(path: &[Command]) -> String {
    let mut out = String::new();
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    let mut last = [0.; 2];
    for command in path {
        let from = last;
        let mut draw = |points: &[[f32; 2]], operator: char| {
            for point in points {
                for axis in 0..2 {
                    low[axis] = low[axis].min(point[axis]);
                    high[axis] = high[axis].max(point[axis]);
                }
                let _ = write!(out, "{:.0} {:.0} ", point[0], point[1]);
            }
            out.push(operator);
            out.push('\n');
            last = *points.last().expect("a point");
        };
        match command {
            Command::MoveTo(p) => draw(&[[p.x, p.y]], 'm'),
            Command::LineTo(p) => draw(&[[p.x, p.y]], 'l'),
            Command::CurveTo(a, b, p) => draw(&[[a.x, a.y], [b.x, b.y], [p.x, p.y]], 'c'),
            Command::QuadTo(c, p) => {
                let (c, p) = ([c.x, c.y], [p.x, p.y]);
                // A curve of the third degree with the same shape.
                let toward = |end: [f32; 2]| [0, 1].map(|i| end[i] + (c[i] - end[i]) * 2. / 3.);
                draw(&[toward(from), toward(p), p], 'c')
            }
            Command::Close => out.push_str("h\n"),
        }
    }
    if out.is_empty() {
        return "0 0 0 0 d1".into();
    }
    let [left, bottom] = low.map(f32::floor);
    let [right, top] = high.map(f32::ceil);
    format!("{left} {bottom} {right} {top} d1\n{out}f")
}

fn write_font(drawings: &[Drawing], file: &mut File) -> io::Result<usize> {
    let [mut procedures, mut names, mut widths, mut texts] = [(); 4].map(|()| String::new());
    let mut pictures = String::new();
    let mut mapped = 0;
    for (code, drawing) in drawings.iter().enumerate() {
        let width = number(drawing.width);
        let mut commands = format!("{width} 0 {}", drawing.commands);
        if let Some(picture) = &drawing.picture {
            let id = write_picture(picture, file)?;
            let _ = write!(pictures, "/I{code} {id} 0 R");
            let _ = write!(commands, "/I{code} Do");
        }
        let id = file.stream("", commands.as_bytes())?;
        let _ = write!(procedures, "/g{code} {id} 0 R");
        let _ = write!(names, "/g{code}");
        let _ = write!(widths, "{width} ");
        if !drawing.text.is_empty() {
            let _ = writeln!(texts, "<{code:02X}><{}>", utf16(&drawing.text));
            mapped += 1;
        }
    }
    let map = file.stream("", character_map(&texts, mapped).as_bytes())?;
    let id = file.reserve();
    file.object(
        id,
        &format!(
            "<</Type/Font/Subtype/Type3/FontBBox[0 0 0 0]/FontMatrix[.001 0 0 .001 0 0]\
             /CharProcs<<{procedures}>>/Encoding<</Type/Encoding/Differences[0{names}]>>\
             /FirstChar 0/LastChar {}/Widths[{widths}]/Resources<</XObject<<{pictures}>>>>\
             /ToUnicode {map} 0 R>>",
            drawings.len() - 1
        ),
    );
    Ok(id)
}

fn write_picture(picture: &Picture, file: &mut File) -> io::Result<usize> {
    let size = format!(
        "/Type/XObject/Subtype/Image/Width {}/Height {}/BitsPerComponent 8",
        picture.width, picture.height
    );
    let (mut colors, mut alpha) = (vec![], vec![]);
    for pixel in picture.pixels.as_chunks::<4>().0 {
        colors.extend(&pixel[..3]);
        alpha.push(pixel[3]);
    }
    let mask = file.stream(&format!("{size}/ColorSpace/DeviceGray"), &alpha)?;
    file.stream(
        &format!("{size}/ColorSpace/DeviceRGB/SMask {mask} 0 R"),
        &colors,
    )
}

// A block may hold no more than a hundred characters.
fn character_map(texts: &str, count: usize) -> String {
    let mut map = String::from(
        "/CIDInit/ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n\
         1 begincodespacerange\n<00><FF>\nendcodespacerange\n",
    );
    let mut lines = texts.lines();
    for start in (0..count).step_by(100) {
        let _ = writeln!(map, "{} beginbfchar", (count - start).min(100));
        for line in lines.by_ref().take(100) {
            map.push_str(line);
            map.push('\n');
        }
        map.push_str("endbfchar\n");
    }
    map + "endcmap\nend\nend"
}

/// The drawing of a page.
#[derive(Default)]
pub(super) struct Canvas {
    out: String,
    font: Option<(usize, f32)>,
    color: Option<u32>,
    // Where the next glyph goes unless it is moved.
    pen: Option<(f32, f32)>,
    begun: bool,
    array: bool,
    string: bool,
}

impl Canvas {
    pub(super) fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// Fill a rectangle. Only before the first glyph.
    pub(super) fn fill(&mut self, color: u32, area: [f32; 4]) {
        debug_assert!(!self.begun);
        self.set_color(color);
        self.out.extend(area.map(|v| number(v) + " "));
        self.out.push_str("re f\n");
    }

    fn set_color(&mut self, color: u32) {
        let [_, rgb @ ..] = color.to_be_bytes();
        self.out
            .extend(rgb.map(|v| number(f32::from(v) / 255.) + " "));
        self.out.push_str("rg\n");
        self.color = Some(color);
    }

    fn end_string(&mut self) {
        if std::mem::take(&mut self.string) {
            self.out.push('>');
        }
    }

    fn end_array(&mut self) {
        self.end_string();
        if std::mem::take(&mut self.array) {
            self.out.push_str("]TJ\n");
        }
    }

    /// Draw a glyph with its origin at this place, counted from the bottom left.
    pub(super) fn glyph(
        &mut self,
        (n, width): (usize, f32),
        size: f32,
        color: u32,
        (x, y): (f32, f32),
    ) {
        if !std::mem::replace(&mut self.begun, true) {
            self.out.push_str("BT\n");
        }
        if self.color != Some(color) {
            self.end_array();
            self.set_color(color);
        }
        let font = n / FONT;
        if self.font != Some((font, size)) {
            self.end_array();
            let _ = writeln!(self.out, "/F{font} {} Tf", number(size));
            self.font = Some((font, size));
        }
        let mut at = x;
        match self.pen {
            Some((pen, line)) if (line - y).abs() < 0.001 => {
                // Moves inside of a line count in thousandths of the text size, to the left.
                let shift = ((pen - x) / size * UNITS).round();
                at = pen - shift / UNITS * size;
                if shift != 0. {
                    self.end_string();
                    if !std::mem::replace(&mut self.array, true) {
                        self.out.push('[');
                    }
                    let _ = write!(self.out, "{shift}");
                }
            }
            _ => {
                self.end_array();
                let _ = writeln!(self.out, "1 0 0 1 {} {} Tm", number(x), number(y));
            }
        }
        if !std::mem::replace(&mut self.array, true) {
            self.out.push('[');
        }
        if !std::mem::replace(&mut self.string, true) {
            self.out.push('<');
        }
        let _ = write!(self.out, "{:02X}", n % FONT);
        self.pen = Some((at + width / UNITS * size, y));
    }

    /// The next glyph starts a row or a label.
    pub(super) fn lift(&mut self) {
        self.pen = None;
    }

    /// Several glyphs stand for this text together.
    pub(super) fn begin_cluster(&mut self, text: &str) {
        self.end_array();
        if !std::mem::replace(&mut self.begun, true) {
            self.out.push_str("BT\n");
        }
        let _ = writeln!(self.out, "/Span<</ActualText<FEFF{}>>>BDC", utf16(text));
    }

    pub(super) fn end_cluster(&mut self) {
        self.end_array();
        self.out.push_str("EMC\n");
    }

    pub(super) fn finish(mut self) -> String {
        self.end_array();
        if self.begun {
            self.out.push_str("ET");
        }
        self.out
    }
}
