//! One line of plain words in one font: a label, or a number that is another
//! each frame. parley works out its scripts, breaks, fonts and caret places
//! before it is shaped, which costs twice what the shaping does. Here a style
//! keeps what a first layout in it found, and further texts are only shaped,
//! with the same font, plan and metrics. The rest of a layout is made if
//! someone asks for it (`TextLayout::parley`).

use crate::{Glyph, Ink, TextStyle, place};
use harfrust::{Direction, Feature, FontRef, NormalizedCoord, ShapeOptions, ShapePlan, ShaperData, ShaperInstance, Tag, UnicodeBuffer, script};
use parley::{FontData, Layout, PositionedLayoutItem};
use std::collections::HashMap;
use std::sync::Arc;

/// What a style's first layout is of: its letters come from one font, or its
/// texts are parley's.
pub(crate) const FIRST: &str = "0a";

pub(crate) struct Plain {
    font: FontData,
    coords: Vec<i16>,
    data: ShaperData,
    instance: ShaperInstance,
    plan: ShapePlan,
    features: Vec<Feature>,
    buffer: Option<UnicodeBuffer>,
    /// The letters of ASCII its font has, a bit each.
    has: u128,
    glyphs: HashMap<u32, Option<Arc<Glyph>>>,
    size: f32,
    upem: f64,
    skew: Option<f64>,
    baseline: f32,
    capitals: f64,
    height: f64,
    pub(crate) style: Arc<TextStyle>,
}

/// A line that was shaped.
pub(crate) struct Shaped {
    pub ink: Ink,
    pub width: f64,
    pub height: f64,
    pub first_line: (f64, f64),
}

/// Whether `text` could be such a line. One with a space at an end is not:
/// what hangs there counts otherwise.
pub(crate) fn is_plain(text: &str) -> bool {
    let b = text.as_bytes();
    b.first().is_some_and(u8::is_ascii_graphic) && b.last().is_some_and(u8::is_ascii_graphic) && b.iter().all(|b| (b' '..=b'~').contains(b))
}

impl Plain {
    /// From the layout of [`FIRST`] in `style`, which breaks nowhere.
    pub(crate) fn of(style: &TextStyle, layout: &Layout<u32>, first_line: (f64, f64)) -> Option<Self> {
        let mut lines = layout.lines();
        let (line, None) = (lines.next()?, lines.next()) else { return None };
        let mut items = line.items();
        let (PositionedLayoutItem::GlyphRun(run), None) = (items.next()?, items.next()) else { return None };
        let r = run.run();
        let font = r.font().clone();
        let coords = r.normalized_coords().to_vec();
        let f = FontRef::from_index(font.data.as_ref(), font.index).ok()?;
        let data = ShaperData::new(&f);
        let instance = ShaperInstance::from_coords(&f, coords.iter().map(|&c| NormalizedCoord::from_bits(c)));
        let features = if style.tabular { vec![Feature::new(Tag::new(b"tnum"), 1, ..)] } else { vec![] };
        let shaper = data.shaper(&f).instance(Some(&instance)).build();
        let upem = shaper.units_per_em() as f64;
        let plan = ShapePlan::new(&shaper, Direction::LeftToRight, Some(script::LATIN), None, &features);
        let map = skrifa::MetadataProvider::charmap(&skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?);
        let has = (b' '..=b'~').filter(|&c| map.map(c).is_some_and(|g| g.to_u32() != 0)).fold(0, |has, c| has | 1 << c);
        let skew = r.synthesis().skew().map(|deg| (deg as f64).to_radians().tan());
        Some(Self { coords, data, instance, plan, features, buffer: None, has, glyphs: HashMap::new(), size: r.font_size(), upem, skew, baseline: run.baseline(), capitals: first_line.1, height: layout.height() as f64, style: Arc::new(style.clone()), font })
    }

    /// `text`, which [`is_plain`], or None when its font lacks a letter of it.
    pub(crate) fn shape(&mut self, text: &str, outlines: &mut crate::outline::Cache) -> Option<Shaped> {
        if !text.bytes().all(|b| self.has >> b & 1 == 1) {
            return None;
        }
        let f = FontRef::from_index(self.font.data.as_ref(), self.font.index).ok()?;
        let shaper = self.data.shaper(&f).instance(Some(&self.instance)).build();
        let mut buffer = self.buffer.take().unwrap_or_default();
        text.chars().enumerate().for_each(|(i, c)| buffer.add(c, i as u32));
        buffer.set_direction(Direction::LeftToRight);
        buffer.set_script(script::LATIN);
        let glyphs = shaper.shape(buffer, ShapeOptions::new().plan(Some(&self.plan)).features(&self.features).point_size(Some(self.size)));
        let scale = self.size / self.upem as f32;
        let mut x = 0f32;
        let mut ink = Ink::default();
        ink.letters.reserve(glyphs.len());
        for (g, at) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
            let glyph = self.glyphs.entry(g.glyph_id).or_insert_with(|| outlines.get(&self.font, g.glyph_id, &self.coords).map(|(g, _)| g));
            if let Some(glyph) = glyph {
                let (gx, gy) = (x + at.x_offset as f32 * scale, self.baseline - at.y_offset as f32 * scale);
                ink.letters.push((glyph.clone(), place(self.size as f64 / self.upem, self.skew, gx as f64, gy as f64)));
            }
            x += at.x_advance as f32 * scale;
        }
        self.buffer = Some(glyphs.clear());
        Some(Shaped { ink, width: x as f64, height: self.height, first_line: (self.baseline as f64, self.capitals) })
    }
}
