//! Words. Each part that can arrive on its own is one small picture.

use crate::gpu::{Gpu, Picture};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, LetterSpacing, Metrics, Shaping, Style, SwashCache, SwashContent, Weight, Wrap, fontdb};
use native_editor_core::{Align, Reveal, Text};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

const FONT: &[u8] = include_bytes!("../../../assets/fonts/InstrumentSans.ttf");

pub struct Part {
    /// Place inside the block, in film pixels: x, y, width, height.
    pub rect: [f32; 4],
    pub picture: Picture,
    /// The part has its own colours, for example an emoji.
    pub colored: bool,
}

/// Laid out text.
pub struct Block {
    pub size: [f32; 2],
    pub parts: Vec<Part>,
}

pub struct Letters {
    gpu: Gpu,
    fonts: Option<(FontSystem, SwashCache)>,
    loaded: HashSet<PathBuf>,
    blocks: HashMap<String, Rc<Block>>,
}

impl Letters {
    pub fn new(gpu: Gpu) -> Self {
        Self { gpu, fonts: None, loaded: HashSet::new(), blocks: HashMap::new() }
    }

    /// Loads a font file once. A font of a pack then works by its name.
    pub fn load(&mut self, file: PathBuf) -> Result<(), String> {
        if self.loaded.contains(&file) {
            return Ok(());
        }
        let done = self.fonts().0.db_mut().load_font_file(&file).map_err(|e| format!("Cannot read the font {}: {e}", file.display()));
        self.loaded.insert(file);
        self.blocks.clear();
        done
    }

    fn fonts(&mut self) -> &mut (FontSystem, SwashCache) {
        self.fonts.get_or_insert_with(|| (FontSystem::new_with_fonts([fontdb::Source::Binary(Arc::new(FONT))]), SwashCache::new()))
    }

    /// Whether this computer has the font.
    pub fn has(&mut self, font: &str) -> bool {
        self.fonts().0.db().faces().any(|f| f.families.iter().any(|(name, _)| name.eq_ignore_ascii_case(font)))
    }

    /// `detail` is output pixels for one film pixel.
    pub fn block(&mut self, t: &Text, detail: f32) -> Rc<Block> {
        let detail = (detail * 8.0).ceil() / 8.0;
        let key = format!(
            "{:?}",
            (
                &t.text,
                t.letter_size.to_bits(),
                &t.font,
                t.weight.to_bits(),
                t.italic,
                t.align,
                t.width.to_bits(),
                t.line_height.to_bits(),
                t.spacing.to_bits(),
                t.upper,
                t.reveal,
                detail.to_bits()
            )
        );
        if let Some(b) = self.blocks.get(&key) {
            return b.clone();
        }
        if self.blocks.len() > 200 {
            self.blocks.clear();
        }
        let gpu = self.gpu.clone();
        let made = Rc::new(lay_out(&gpu, self.fonts(), t, detail));
        self.blocks.insert(key, made.clone());
        made
    }
}

fn lay_out(gpu: &Gpu, (fonts, cache): &mut (FontSystem, SwashCache), t: &Text, detail: f32) -> Block {
    let text = if t.upper { t.text.to_uppercase() } else { t.text.clone() };
    let mut buffer = Buffer::new(fonts, Metrics::new(t.letter_size, t.letter_size * t.line_height));
    buffer.set_wrap(Wrap::WordOrGlyph);
    buffer.set_size(Some(t.width), None);
    let mut attrs = Attrs::new().family(Family::Name(&t.font)).weight(Weight(t.weight as u16)).style(if t.italic { Style::Italic } else { Style::Normal });
    attrs.letter_spacing_opt = Some(LetterSpacing(t.spacing));
    let align = match t.align {
        Align::Left => cosmic_text::Align::Left,
        Align::Center => cosmic_text::Align::Center,
        Align::Right => cosmic_text::Align::Right,
    };
    buffer.set_text(&text, &attrs, Shaping::Advanced, Some(align));
    buffer.shape_until_scroll(fonts, false);

    // The block is as wide as its longest line, so the anchor sits on the words and not on empty space.
    let (mut left, mut right, mut height) = (f32::MAX, f32::MIN, 0.0f32);
    for run in buffer.layout_runs() {
        if let (Some(a), Some(b)) = (run.glyphs.iter().map(|g| g.x).reduce(f32::min), run.glyphs.iter().map(|g| g.x + g.w).reduce(f32::max)) {
            left = left.min(a);
            right = right.max(b);
        }
        height = height.max(run.line_top + run.line_height);
    }
    if left > right {
        return Block { size: [1.0, height.max(1.0)], parts: vec![] };
    }

    struct Glyph {
        x: i32,
        y: i32,
        size: [u32; 2],
        data: Vec<u8>,
        colored: bool,
    }
    let mut parts: Vec<Vec<Glyph>> = vec![];
    for run in buffer.layout_runs() {
        let mut word = usize::MAX;
        let mut fresh = true;
        for g in run.glyphs {
            let blank = run.text.get(g.start..g.end).is_some_and(|s| s.chars().all(char::is_whitespace));
            let new = match t.reveal {
                Reveal::None => parts.is_empty(),
                Reveal::Lines => fresh,
                Reveal::Letters => true,
                Reveal::Words => {
                    let starts = run.text.get(..g.start).map_or(0, |before| {
                        before.split_whitespace().count() - usize::from(!before.ends_with(char::is_whitespace) && !before.trim().is_empty())
                    });
                    let new = starts != word || fresh;
                    if !blank {
                        word = starts;
                    }
                    new
                }
            };
            if blank {
                continue;
            }
            if new {
                parts.push(vec![]);
            }
            fresh = false;
            let place = g.physical((-left * detail, run.line_y * detail), detail);
            if let Some(image) = cache.get_image(fonts, place.cache_key).as_ref().filter(|i| i.placement.width > 0 && i.placement.height > 0) {
                let colored = matches!(image.content, SwashContent::Color);
                let data = match image.content {
                    SwashContent::Color => {
                        image.data.as_chunks::<4>().0.iter().flat_map(|p| [mul(p[0], p[3]), mul(p[1], p[3]), mul(p[2], p[3]), p[3]]).collect()
                    }
                    SwashContent::Mask => image.data.iter().flat_map(|a| [*a; 4]).collect(),
                    SwashContent::SubpixelMask => image.data.as_chunks::<4>().0.iter().flat_map(|p| [p[1]; 4]).collect(),
                };
                if let Some(part) = parts.last_mut() {
                    part.push(Glyph {
                        x: place.x + image.placement.left,
                        y: place.y - image.placement.top,
                        size: [image.placement.width, image.placement.height],
                        data,
                        colored,
                    });
                }
            }
        }
    }

    let parts = parts.into_iter().filter(|p| !p.is_empty()).map(|glyphs| {
        const EDGE: i32 = 1; // clear pixels around the part, so its edge stays smooth when it moves
        let x0 = glyphs.iter().map(|g| g.x).min().unwrap_or(0) - EDGE;
        let y0 = glyphs.iter().map(|g| g.y).min().unwrap_or(0) - EDGE;
        let x1 = glyphs.iter().map(|g| g.x + g.size[0] as i32).max().unwrap_or(1) + EDGE;
        let y1 = glyphs.iter().map(|g| g.y + g.size[1] as i32).max().unwrap_or(1) + EDGE;
        let limit = gpu.device.limits().max_texture_dimension_2d;
        let size = [((x1 - x0) as u32).min(limit), ((y1 - y0) as u32).min(limit)];
        let mut bytes = vec![0u8; size[0] as usize * size[1] as usize * 4];
        for g in &glyphs {
            for row in 0..g.size[1] as i32 {
                for column in 0..g.size[0] as i32 {
                    let (x, y) = ((g.x - x0 + column) as usize, (g.y - y0 + row) as usize);
                    if x >= size[0] as usize || y >= size[1] as usize {
                        continue;
                    }
                    let (from, to) = ((row as usize * g.size[0] as usize + column as usize) * 4, (y * size[0] as usize + x) * 4);
                    let over = 255 - g.data[from + 3];
                    for i in 0..4 {
                        bytes[to + i] = g.data[from + i].saturating_add(mul(bytes[to + i], over));
                    }
                }
            }
        }
        Part {
            rect: [x0 as f32 / detail, y0 as f32 / detail, size[0] as f32 / detail, size[1] as f32 / detail],
            picture: Picture::from_rgba(gpu, size, &bytes),
            colored: glyphs.iter().any(|g| g.colored),
        }
    });
    Block { size: [right - left, height], parts: parts.collect() }
}

fn mul(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}
