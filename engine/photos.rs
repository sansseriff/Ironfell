//! Scope storage owns the binary. The worker keeps verified PNGs for this
//! document. Live pages hold the GPU references, including across duplicates.
use super::*;
use crate::target::Target;
use crate::solids::MAX_SIDE;
use base64::Engine;
use iron_document::{
    AssetRef, LeafStruct, Op, OrderKey, Slot, TypeId, Value as V,
    facet::{Frame, Name, Raster, Size, Transform2d},
};
use sha2::{Digest, Sha256};
use iron_document::tables::HashMap;
use std::{rc::Weak};

pub type Bin = HashMap<String, Photo>;
pub struct Photo {
    png: Vec<u8>,
    pub size: UVec2,
    pub view: Weak<Target>,
    pub see_through: bool,
    first: Option<Vec<u8>>,
}
impl Photo {
    /// Premultiplied, as all that is uploaded is.
    pub fn pixels(&mut self) -> Vec<u8> {
        let mut all = self.first.take().unwrap_or_else(|| decode_bytes(&self.png).expect("verified PNG").1);
        if self.see_through {
            all.as_chunks_mut().0.iter_mut().for_each(|p| *p = iron_document::raster::premultiplied(*p));
        }
        all
    }
}
pub fn supply(bin: &mut Bin, hash: &str, png: &str) -> Result<UVec2, String> {
    if !iron_document::assets::is_valid_hash(hash) || png.len() > MAX_PNG_BYTES.div_ceil(3) * 4 {
        return Err("Invalid image hash or excessive PNG size".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(png)
        .map_err(|_| "Invalid PNG encoding")?;
    if format!("{:x}", Sha256::digest(&bytes)) != hash {
        return Err("Image hash mismatch".into());
    }
    if let Some(photo) = bin.get(hash) {
        return Ok(photo.size);
    }
    let (size, pixels) = decode_bytes(&bytes).ok_or("Invalid or oversized PNG")?;
    bin.insert(
        hash.into(),
        Photo {
            png: bytes,
            size,
            view: Weak::new(),
            see_through: pixels.chunks_exact(4).any(|p| p[3] < 255),
            first: Some(pixels),
        },
    );
    Ok(size)
}

pub fn place(
    doc: &mut Store,
    v: &View,
    at: kurbo::Point,
    hash: &str,
    name: &str,
    size: UVec2,
) -> Result<NodeId, String> {
    if doc.writes_frozen() || v.page.is_session() {
        return Err("Choose an editable 2D view".into());
    }
    let world = v.world(at);
    let dest = shapes::destination(doc, v.page, world).ok_or("Choose a 2D destination")?;
    let center = dest.local * world;
    let (w, h) = (size.x as f64, size.y as f64);
    let scale = (0.75 * (v.rect[2] as f64 / w).min(v.rect[3] as f64 / h)
        / v.transform.as_coeffs()[0])
        .min(1.);
    let n = |v| Slot::Const(V::Number(v));
    let tree = doc.tree();
    let id = tree.next_ids(1)[0];
    let order = tree
        .children(dest.parent)
        .last()
        .and_then(|&s| tree.live(s))
        .map_or_else(OrderKey::first, |s| OrderKey::after(&s.order));
    let facets = vec![
        Name {
            text: Slot::Const(V::Str(name.chars().take(240).collect())),
        }
        .wrap(),
        Transform2d {
            x: n(center.x - w * scale * 0.5),
            y: n(center.y - h * scale * 0.5),
            ..Default::default()
        }
        .wrap(),
        Size {
            w: n(w * scale),
            h: n(h * scale),
        }
        .wrap(),
        Frame {
            x0: n(0.),
            y0: n(0.),
            x1: n(w),
            y1: n(h),
        }
        .wrap(),
        Raster {
            cols: n(w),
            rows: n(h),
            values: Slot::Const(V::Asset(AssetRef::parse(hash).ok_or("Invalid asset")?)),
            ..Default::default()
        }
        .wrap(),
    ];
    crate::document::commit_human(
        doc,
        "Place image".into(),
        vec![Op::Create {
            id,
            ty: TypeId::lookup("raster").unwrap(),
            parent: Some(dest.parent),
            order,
            facets,
        }],
    )?;
    Ok(id)
}

/// A new image plane at the origin of a 3D composition.
pub fn stand(doc: &mut Store, page: &str, hash: &str, name: &str, size: UVec2) -> Result<serde_json::Value, String> {
    use iron_document::composition::{Dims, dims};
    let parent: NodeId = page.parse().map_err(|_| "Invalid composition")?;
    if parent.is_session() || dims(doc.tree(), parent) != Some(Dims::Three) {
        return Err("Import an image into a 3D composition".into());
    }
    let plan = iron_document::edit::plan_intents(doc, &serde_json::json!([{
        "op": "create", "type": "mesh", "in": page, "id": "$image", "props": {
            "name": name.chars().take(240).collect::<String>(),
            "mesh.asset": "image", "mesh.look": "unlit", "mesh.image": hash,
            "mesh.image_width": size.x, "mesh.image_height": size.y,
        }
    }]))
    .map_err(|e| e.message())?;
    let id = plan.aliases["$image"];
    let version = crate::document::commit_human(doc, "Import image".into(), plan.ops)?;
    Ok(serde_json::json!({"ok": true, "id": id.to_string(), "version": version}))
}

const MAX_PNG_BYTES: usize = 4 * 1024 * 1024;
const MAX_PIXELS: u64 = 8_000_000;
fn header_size_bytes(bytes: &[u8]) -> Option<UVec2> {
    if bytes.len() > MAX_PNG_BYTES || bytes.len() < 33 {
        return None;
    }
    if bytes[..8] != [137, 80, 78, 71, 13, 10, 26, 10] || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let be = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    let size = UVec2::new(be(16), be(20));
    within(size).then_some(size)
}

fn within(size: UVec2) -> bool {
    size.min_element() >= 1
        && size.max_element() <= MAX_SIDE
        && size.x as u64 * size.y as u64 <= MAX_PIXELS
}

fn decode_bytes(bytes: &[u8]) -> Option<(UVec2, Vec<u8>)> {
    let header = header_size_bytes(bytes)?;
    // The decoder's own allocations; the output buffer is ours, and bounded
    // by the header check.
    let limits = png::Limits {
        bytes: 16 * 1024 * 1024,
    };
    let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(bytes), limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let size = UVec2::new(reader.info().width, reader.info().height);
    if size != header || !within(size) {
        return None;
    }
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight {
        return None;
    }
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buffer).ok()?;
    let (width, height) = (size.x as usize, size.y as usize);
    let channels = color.samples();
    if frame.width != size.x
        || frame.height != size.y
        || frame.line_size < width * channels
        || frame.line_size * height > buffer.len()
    {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in buffer.chunks_exact(frame.line_size).take(height) {
        let row = &row[..width * channels];
        match color {
            png::ColorType::Rgba => rgba.extend_from_slice(row),
            png::ColorType::Rgb => row
                .chunks_exact(3)
                .for_each(|p| rgba.extend_from_slice(&[p[0], p[1], p[2], 255])),
            png::ColorType::GrayscaleAlpha => row
                .chunks_exact(2)
                .for_each(|p| rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]])),
            png::ColorType::Grayscale => row
                .iter()
                .for_each(|&g| rgba.extend_from_slice(&[g, g, g, 255])),
            png::ColorType::Indexed => return None,
        }
    }
    Some((size, rgba))
}

#[test]
fn a_see_through_picture_is_uploaded_premultiplied() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4nGNocFBoOJFi9B8ADrgDvhRkOMwAAAAASUVORK5CYII=";
    let hash = format!("{:x}", Sha256::digest(base64::engine::general_purpose::STANDARD.decode(png).unwrap()));
    let mut bin = Bin::default();
    supply(&mut bin, &hash, png).unwrap();
    // Also when it is decoded again.
    for _ in 0..2 {
        assert_eq!(bin.get_mut(&hash).unwrap().pixels(), [64, 32, 16, 128, 200, 100, 50, 255]);
    }
}
