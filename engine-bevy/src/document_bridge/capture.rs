//! Temporary content-only views and asynchronous GPU readback for agent vision.
use bevy::prelude::*;
use bevy::render::gpu_readback::{ReadbackComplete, ReadbackOnce};
use base64::Engine;
use iron_document::{NodeId, composition::{self, Dims}};
use std::collections::BTreeMap;
use super::{DocumentStore, DocumentOrigin, PanelView, PanelViews, SpatialScene, planes::PlaneLayer};
use crate::vector::{DisplayList, Offscreen, VectorLayer, VectorView, ViewTarget2d, order};

/// Captures in flight at once.
const MAX_PENDING: usize = 4;
/// A finished result nobody polled (the page reloaded, a script gave up) is
/// dropped after this long, so it never holds a slot or its bytes for good.
const RESULT_TTL_SECS: f64 = 30.;
/// Frames the content's bounds must hold still before the pixels are read:
/// long enough for the renderer to prepare and draw the view at that size.
const SETTLE_FRAMES: u32 = 3;
/// Padding around the content, in document px.
const PADDING: f64 = 16.;
/// A picture's longest edge, px: what a vision model reads at full detail.
const MAX_EDGE: f64 = 1568.;
/// A 3D picture's size, px: 4:3, and small enough that its PNG stays under
/// the size limit whatever it shows.
const VIEW_3D: UVec2 = UVec2::new(800, 600);
/// Frames a free-running 3D view may keep re-rendering before it is read
/// anyway: its version never holds still.
const LIVE_FRAMES: u32 = 30;
/// Frames a 2D picture waits for a layout glide to land before it is read anyway.
const GLIDE_FRAMES: u32 = 120;

#[derive(Resource, Default)]
pub struct Captures {
    next: u64,
    results: BTreeMap<u64, Entry>,
}
struct Entry {
    value: serde_json::Value,
    /// `Time` elapsed when the result was made (or the request, while pending).
    at: f64,
    origin: String,
}
impl Entry {
    fn pending(&self) -> bool { self.value.get("pending").is_some() }
}
impl Captures {
    fn finish(&mut self, ticket: u64, value: serde_json::Value, now: f64) {
        if let Some(entry) = self.results.get_mut(&ticket) { entry.value = value; entry.at = now; }
    }
    /// Drop finished results that were never polled in time, and anything
    /// from a document that is no longer open.
    fn prune(&mut self, now: f64, origin: &str) {
        // A pending capture ends itself within 600 frames; one far older lost its view.
        self.results.retain(|_, e| e.origin == origin && now - e.at <= if e.pending() { 4. * RESULT_TTL_SECS } else { RESULT_TTL_SECS });
    }
}

#[derive(Component)]
pub struct CaptureView {
    pub(super) ticket: u64,
    pub(super) source: NodeId,
    /// A 3D picture's camera node; none: the derived default view.
    pub(super) camera: Option<NodeId>,
    three: bool,
    origin: String,
    frames: u32,
    /// Frames since `frame` last changed.
    still: u32,
    /// What a 2D picture frames; see [`Crop`].
    crop: Crop,
    /// The panel whose visible region `crop` holds, reported in the frame.
    panel: Option<String>,
    /// A 2D picture's framing as last drawn; the one its pixels are read with.
    frame: Frame,
    size: UVec2,
    stride: usize,
    reading: bool,
    /// The page colour transparent pixels flatten onto (`render::page_colour`), sRGB bytes.
    background: [u8; 3],
    /// The 3D textures it shows (`nest::EmbedViews` under its key), with
    /// their versions, as of last frame.
    textures: Vec<(AssetId<Image>, UVec2, u32)>,
}
impl CaptureView {
    /// The key its 3D views go under: its own camera's, or for a 2D picture
    /// the prefix of the embeds `render` draws in its plane.
    pub(super) fn key(&self) -> String {
        if self.three { format!("capture/{}", self.ticket) } else { format!("plane/{}", self.source) }
    }
    /// A 3D picture's texture size.
    pub(super) fn camera_size(&self) -> Option<UVec2> { self.three.then_some(VIEW_3D) }
    /// How its pixels map to its composition. A 3D picture says only its
    /// size and camera: its pixels map to rays, not composition points.
    fn frame_json(&self) -> serde_json::Value {
        if !self.three {
            let mut json = self.frame.json(self.source);
            if let Some(panel) = &self.panel { json["panel"] = panel.as_str().into(); }
            return json;
        }
        serde_json::json!({"dims": "3d", "composition": self.source.to_string(), "pixel": "corner",
            "camera": self.camera.map(|c| c.to_string()), "size": [self.size.x, self.size.y]})
    }
    /// Count a frame towards the read, given the 3D textures it shows now
    /// (`nest::collect_embed_views` gives it their cameras): each must exist,
    /// keep its image and size, and stop re-rendering (or have free-run for
    /// `LIVE_FRAMES`). Whether it may be read now.
    fn settle(&mut self, shown: Option<Vec<(AssetId<Image>, UVec2, u32)>>) -> bool {
        let Some(shown) = shown else { self.still = 0; return false };
        let moved = shown.len() != self.textures.len() || shown.iter().zip(&self.textures).any(|(a, b)| (a.0, a.1) != (b.0, b.1));
        let rendering = shown != self.textures;
        self.textures = shown;
        self.still = if moved { 0 } else { self.still + 1 };
        self.still >= SETTLE_FRAMES && (!rendering || self.still >= LIVE_FRAMES)
    }
}

/// Resolve once by the same rules for texture demand and picture creation.
pub(crate) fn target(doc: iron_document::Tree<'_>, source: &str) -> Result<(NodeId, Option<NodeId>, bool), String> {
    let node = if source.starts_with('#') { source.parse::<NodeId>().map_err(|e| e.to_string())? } else {
        iron_document::composition::compositions(doc).into_iter()
            .find(|&id| doc.get::<iron_document::facet::Name>(id)
                .and_then(|n| n.text.constant()).and_then(|v| v.as_str()).is_some_and(|name| name.eq_ignore_ascii_case(source)))
            .ok_or_else(|| format!("no composition named {source}"))?
    };
    // A camera node pictures its 3D composition through itself.
    let camera = doc.live(node).filter(|n| n.ty.name() == "camera").map(|n| n.id);
    let id = match camera { Some(c) => composition::composition_of(doc, c).ok_or("the camera is in no composition")?, None => node };
    let three = match doc.is_live(id).then(|| composition::dims(doc, id)).flatten() {
        Some(Dims::Two) if camera.is_none() => false,
        Some(Dims::Three) => true,
        _ => return Err("expected a 2D or 3D composition, or a camera in a 3D one".into()),
    };
    Ok((id, camera, three))
}

/// Start a picture of `source`. A 2D one frames its content unless given a
/// `region` (`[x0, y0, x1, y1]`, composition px) or a `panel` showing it
/// (its visible region, at the panel's window px per composition px unless
/// that exceeds `MAX_EDGE`); `density` sets picture px per composition px.
/// A 3D picture takes none of them.
pub fn start(world: &mut World, source: &str, region: Option<Vec<f64>>, density: Option<f64>, panel: Option<String>) -> Result<u64, String> {
    let store = world.resource::<DocumentStore>();
    let doc = store.0.tree();
    let (id, camera, three) = target(doc, source)?;
    if three && (region.is_some() || density.is_some() || panel.is_some()) {
        return Err("region, density and panel frame 2D compositions; a 3D picture is its camera's whole view".into());
    }
    let crop = match &panel {
        Some(_) if region.is_some() => return Err("pass region or panel, not both".into()),
        Some(name) => {
            let view = world.resource::<PanelViews>().get(name).ok_or_else(|| format!("no panel named {name}"))?;
            Crop::panel(view, id, density)?
        }
        None => Crop::new(region, density)?,
    };
    let origin = world.resource::<DocumentOrigin>().instance.clone();
    let now = world.resource::<Time>().elapsed_secs_f64();
    let mut captures = world.resource_mut::<Captures>();
    captures.prune(now, &origin);
    if captures.results.values().filter(|e| e.pending()).count() >= MAX_PENDING { return Err("too many pending pictures".into()); }
    captures.next += 1;
    let ticket = captures.next;
    captures.results.insert(ticket, Entry { value: serde_json::json!({"pending": true}), at: now, origin: origin.clone() });
    world.spawn(CaptureView { ticket, source: id, camera, three, origin, crop, panel, frames: 0, still: 0, frame: Frame::ZERO, size: UVec2::ONE, stride: 0, reading: false, background: [255; 3], textures: Vec::new() });
    world.resource_mut::<crate::ActivityControl>().remaining_frames = 10;
    Ok(ticket)
}

pub fn poll(world: &mut World, ticket: u64, cancel: bool) -> serde_json::Value {
    world.resource_mut::<crate::ActivityControl>().remaining_frames = 10;
    let result = world.resource::<Captures>().results.get(&ticket).map(|e| e.value.clone())
        .unwrap_or_else(|| serde_json::json!({"ok": false, "error": "picture ticket expired"}));
    if cancel || result.get("pending").is_none() {
        world.resource_mut::<Captures>().results.remove(&ticket);
        let entities: Vec<_> = world.query::<(Entity, &CaptureView)>().iter(world)
            .filter_map(|(e, v)| (v.ticket == ticket).then_some(e)).collect();
        for entity in entities { world.despawn(entity); }
    }
    result
}

/// What a 2D picture frames: a fixed region (composition px) or, when none,
/// its content padded by `PADDING`; at a density, or when none, 1 or less to
/// fit `MAX_EDGE`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Crop {
    region: Option<kurbo::Rect>,
    density: Option<f64>,
}
impl Crop {
    /// A request's region and density, checked: a fixed region must fit
    /// `MAX_EDGE` now; content is checked as it is framed.
    fn new(region: Option<Vec<f64>>, density: Option<f64>) -> Result<Crop, String> {
        if density.is_some_and(|d| !(d.is_finite() && d > 0.)) { return Err("density must be a positive number".into()); }
        let region = match region.as_deref() {
            None => None,
            Some(&[x0, y0, x1, y1]) if [x0, y0, x1, y1].iter().all(|v| v.is_finite()) && x0 < x1 && y0 < y1 => Some(kurbo::Rect::new(x0, y0, x1, y1)),
            Some(_) => return Err("region must be [x0, y0, x1, y1], finite, with x0 < x1 and y0 < y1".into()),
        };
        let crop = Crop { region, density };
        if region.is_some() { Frame::new(None, crop)?; }
        Ok(crop)
    }
    /// What `view` shows of composition `id` now: its visible region, at its
    /// window px per composition px (so each picture px is one screen px), or
    /// less to fit `MAX_EDGE`, unless `density` says otherwise.
    fn panel(view: &PanelView, id: NodeId, density: Option<f64>) -> Result<Crop, String> {
        if view.composition != Some(id) || view.dims != Dims::Two || view.observes.is_some() {
            return Err(format!("panel {} does not show {id} as a 2D view", view.panel));
        }
        let r = view.rect;
        if !(r.w > 0. && r.h > 0. && view.zoom > 0.) { return Err(format!("panel {} is not visible", view.panel)); }
        let visible = view.affine().inverse().transform_rect_bbox(kurbo::Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64));
        let fit = MAX_EDGE / visible.width().max(visible.height());
        let density = density.unwrap_or((view.zoom as f64).min(fit));
        Crop::new(Some(vec![visible.x0, visible.y0, visible.x1, visible.y1]), Some(density))
    }
}

/// How a 2D picture's pixels map to its composition: the region drawn, at
/// what density, into how many pixels. The renderer draws with its `layer`'s
/// `PlaneLayer::affine`, so the metadata an agent gets is the transform the
/// pixels were made with, not an estimate of it.
///
/// Pixel coordinates are continuous, from the picture's top-left corner, x
/// right and y down ("corner"): integer values are pixel edges, so column
/// `i`, row `j` covers `[i, i+1) × [j, j+1)` and its centre is
/// `[i + 0.5, j + 0.5]`. A composition point `p` is at pixel
/// `(p - origin) × density`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    /// The painted content's bounds, composition px; none when it paints
    /// nothing (the region is then a 100 px square at the origin).
    content: Option<kurbo::Rect>,
    /// What the picture is framed on: the requested region, or the content
    /// padded. Its top-left corner is pixel `[0, 0]`.
    region: kurbo::Rect,
    /// Picture px per composition px: as requested, or 1 or less to fit `MAX_EDGE`.
    density: f64,
    /// The picture's width and height, px: the region's, rounded up.
    size: UVec2,
}
impl Frame {
    const ZERO: Frame = Frame { content: None, region: kurbo::Rect::ZERO, density: 1., size: UVec2::ONE };

    /// Frame `content` (composition px) as `crop` asks; an error when the
    /// picture would exceed `MAX_EDGE`.
    fn new(content: Option<kurbo::Rect>, crop: Crop) -> Result<Frame, String> {
        let region = crop.region.unwrap_or_else(|| content.unwrap_or(kurbo::Rect::new(0., 0., 100., 100.)).inflate(PADDING, PADDING));
        let density = crop.density.unwrap_or((MAX_EDGE / region.width().max(region.height())).min(1.));
        // Whole pixels, forgiving the rounding of a density that just fits.
        let edge = |len: f64| (len * density - 1e-9).ceil().max(1.);
        let (w, h) = (edge(region.width()), edge(region.height()));
        if w > MAX_EDGE || h > MAX_EDGE {
            return Err(format!("the picture would be {w}×{h} px, over {MAX_EDGE} px a side: crop a smaller region or lower density"));
        }
        Ok(Frame { content, region, density, size: UVec2::new(w as u32, h as u32) })
    }
    /// The layer that draws `source` so framed; its `affine` maps
    /// composition px to picture px.
    fn layer(&self, source: NodeId) -> PlaneLayer {
        PlaneLayer { embed: source, source, region: self.region, density: self.density }
    }
    /// What the whole picture covers, composition px: from the region's
    /// top-left corner, the picture's size over the density (a little past the
    /// region where its size was rounded up).
    fn bounds(&self) -> kurbo::Rect {
        let o = self.region.origin();
        kurbo::Rect::new(o.x, o.y, o.x + self.size.x as f64 / self.density, o.y + self.size.y as f64 / self.density)
    }
    fn json(&self, composition: NodeId) -> serde_json::Value {
        let rect = |r: kurbo::Rect| [r.x0, r.y0, r.x1, r.y1];
        serde_json::json!({
            "dims": "2d", "composition": composition.to_string(), "pixel": "corner",
            "size": [self.size.x, self.size.y], "density": self.density,
            "origin": [self.region.x0, self.region.y0], "bounds": rect(self.bounds()),
            "region": rect(self.region), "content": self.content.map(rect),
        })
    }
}

/// The capture framing for `source` now.
fn framing(spatial: &SpatialScene, source: NodeId, crop: Crop) -> Result<Frame, String> {
    Frame::new(super::nest::content_bounds(spatial, source), crop)
}

/// The 3D textures under `key` (its own camera, or embeds inside it), each
/// with its version; none while one has no texture yet.
fn textures(views: &super::EmbedViews, images: &super::EmbedImages, key: &str) -> Option<Vec<(AssetId<Image>, UVec2, u32)>> {
    views.0.iter().filter(|v| v.key == key || v.key.strip_prefix(key).is_some_and(|rest| rest.starts_with('/')))
        .map(|v| images.0.get(&v.key).map(|i| (i.image.id(), i.size, i.version))).collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn advance(
    mut commands: Commands, spatial: Res<SpatialScene>, origin: Res<DocumentOrigin>, store: Res<DocumentStore>, time: Res<Time>,
    mut captures: ResMut<Captures>, mut active: ResMut<crate::ActivityControl>, clear: Res<ClearColor>,
    (embed_views, embed_images): (Res<super::EmbedViews>, Res<super::EmbedImages>),
    mut views: Query<(Entity, &mut CaptureView, Option<&ViewTarget2d>, Option<&mut PlaneLayer>, Option<&mut VectorView>)>,
) {
    let now = time.elapsed_secs_f64();
    for (entity, mut capture, target, layer, vview) in &mut views {
        active.remaining_frames = active.remaining_frames.max(10);
        capture.frames += 1;
        // The same scope can be reloaded with the origin unchanged: a deleted
        // composition would otherwise render as a blank white success.
        let gone = !store.0.tree().is_live(capture.source) || capture.camera.is_some_and(|c| !store.0.tree().is_live(c));
        if capture.frames > 600 || gone || capture.origin != origin.instance || !captures.results.contains_key(&capture.ticket) {
            let error = if gone { "the composition no longer exists" } else { "picture capture expired or document changed" };
            captures.finish(capture.ticket, serde_json::json!({"ok": false, "error": error}), now);
            commands.entity(entity).despawn();
            continue;
        }
        if capture.reading { continue; }
        capture.background = super::render::page_colour(&store.0, capture.source, clear.0).map(|c| (c.clamp(0., 1.) * 255. + 0.5) as u8)[..3].try_into().expect("rgb");
        let shown = textures(&embed_views, &embed_images, &capture.key());
        if capture.three {
            // Read straight from its camera's texture.
            if capture.settle(shown) && let Some(image) = embed_images.0.get(&capture.key()) {
                capture.size = image.size;
                capture.stride = (crate::vector::view_composite::bucket(image.size).x as usize * 4).div_ceil(256) * 256;
                capture.reading = true;
                commands.entity(entity).insert(ReadbackOnce::texture(image.image.clone())).observe(captured);
            }
            continue;
        }
        // Frame the content every frame until the pixels are read: text and
        // embeds that settle after the request change the bounds, and the
        // read waits until they have held still.
        let frame = match framing(&spatial, capture.source, capture.crop) {
            Ok(frame) => frame,
            Err(error) => {
                captures.finish(capture.ticket, serde_json::json!({"ok": false, "error": error}), now);
                commands.entity(entity).despawn();
                continue;
            }
        };
        let size = frame.size;
        if capture.frames == 1 {
            commands.entity(entity).insert((DisplayList::default(), Offscreen,
                VectorView { pos: UVec2::ZERO, size },
                VectorLayer::screen(order::DOCUMENT_2D).in_view(entity),
                frame.layer(capture.source)));
        } else if frame != capture.frame {
            if let Some(mut layer) = layer { *layer = frame.layer(capture.source); }
            if let Some(mut vview) = vview { vview.size = size; }
        }
        // A layout still easing (a stack making room for a model that just
        // answered) is read where it lands, not on its way; a page that
        // never stops relaying out (a clock resizing it) is read anyway.
        let easing = store.0.gliding() && capture.frames < GLIDE_FRAMES;
        if capture.frames == 1 || frame != capture.frame || easing {
            capture.frame = frame;
            capture.size = size;
            capture.still = 0;
            continue;
        }
        if capture.settle(shown) && let Some(target) = target && target.bucket.x >= size.x && target.bucket.y >= size.y {
            capture.stride = (target.bucket.x as usize * 4).div_ceil(256) * 256;
            capture.reading = true;
            commands.entity(entity).insert(ReadbackOnce::texture(target.image.clone())).observe(captured);
        }
    }
}

fn captured(event: On<ReadbackComplete>, mut commands: Commands, views: Query<&CaptureView>, mut captures: ResMut<Captures>, time: Res<Time>) {
    let Ok(view) = views.get(event.entity) else { return };
    if !captures.results.contains_key(&view.ticket) { return; }
    // The 2D texture is premultiplied; a 3D camera's is straight.
    let result = encode(&event.data, view.size, view.stride, !view.three, view.background)
        .map(|(data, pixels)| serde_json::json!({"ok": true, "node": view.source.to_string(), "frame": view.frame_json(), "pixels": pixels.json(),
            "image": {"name": format!("{} composition", view.source), "mediaType": "image/png", "data": data}}))
        .unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error}));
    captures.finish(view.ticket, result, time.elapsed_secs_f64());
    commands.entity(event.entity).despawn();
}

/// What a picture's pixels hold, measured while they are flattened: whether
/// every pixel shows one colour, the top-left pixel's colour as encoded, the
/// share of pixels the texture left fully transparent, the share that differ
/// from the top-left pixel, and the box (pixel corners) those cover. It says
/// what was drawn, not why: a uniform picture may be blank or one fill.
#[derive(Debug, Default, PartialEq)]
struct Pixels { total: u64, corner: [u8; 3], transparent: u64, differ: u64, bounds: Option<[u32; 4]> }
impl Pixels {
    fn add(&mut self, x: u32, y: u32, alpha: u8, rgb: [u8; 3]) {
        if self.total == 0 { self.corner = rgb; }
        self.total += 1;
        self.transparent += (alpha == 0) as u64;
        if rgb != self.corner {
            self.differ += 1;
            let b = self.bounds.get_or_insert([x, y, x + 1, y + 1]);
            *b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
    }
    fn json(&self) -> serde_json::Value {
        let share = |n: u64| n as f64 / self.total.max(1) as f64;
        serde_json::json!({"uniform": self.differ == 0, "corner": self.corner, "transparent": share(self.transparent),
            "differs": share(self.differ), "differsBounds": self.bounds})
    }
}

/// The picture as a PNG, flattened onto `background` (the page colour,
/// sRGB bytes): what a person sees behind the content in that theme.
fn encode(data: &[u8], size: UVec2, stride: usize, premultiplied: bool, background: [u8; 3]) -> Result<(String, Pixels), String> {
    let width = size.x as usize * 4;
    if stride < width || data.len() < stride * size.y as usize { return Err("incomplete GPU picture".into()); }
    let mut pixels = Vec::with_capacity(width * size.y as usize);
    let mut stats = Pixels::default();
    for (y, row) in data.chunks(stride).take(size.y as usize).enumerate() {
        for (x, p) in row[..width].chunks_exact(4).enumerate() {
            // Flattened onto the page colour. Both textures hold sRGB-encoded
            // bytes (`Rgba8Unorm` from a 2D target, `Rgba8UnormSrgb` from a camera).
            let alpha = p[3] as u16;
            let flat = |c: u8, bg: u8| {
                let under = ((bg as u16 * (255 - alpha) + 127) / 255) as u8;
                if premultiplied { c.saturating_add(under) } else { (((c as u16 * alpha + 127) / 255) as u8).saturating_add(under) }
            };
            let rgb = [flat(p[0], background[0]), flat(p[1], background[1]), flat(p[2], background[2])];
            stats.add(x as u32, y as u32, p[3], rgb);
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, size.x, size.y);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&pixels).map_err(|e| e.to_string())?;
    }
    if bytes.len() > 2_100_000 { return Err("picture too large; reduce composition detail".into()); }
    Ok((base64::engine::general_purpose::STANDARD.encode(bytes), stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(b64: &str) -> (u32, u32, Vec<u8>) {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info.width, info.height, buf)
    }

    #[test]
    fn encode_skips_row_padding_and_flattens_premultiplied_pixels_onto_white() {
        // 2×2 in a texture whose rows are padded to 256 bytes (wgpu's copy
        // alignment) and wider than the picture (a bucketed target).
        let stride = 256;
        let mut data = vec![0xAB; stride * 3];
        let px = |data: &mut Vec<u8>, x: usize, y: usize, p: [u8; 4]| data[y * stride + x * 4..][..4].copy_from_slice(&p);
        px(&mut data, 0, 0, [0, 0, 0, 0]);         // transparent → white
        px(&mut data, 1, 0, [128, 0, 0, 128]);     // half red, premultiplied
        px(&mut data, 0, 1, [10, 20, 30, 255]);    // opaque, unchanged
        px(&mut data, 1, 1, [0, 0, 0, 255]);       // opaque black
        let (w, h, pixels) = decode(&encode(&data, UVec2::new(2, 2), stride, true, [255; 3]).unwrap().0);
        assert_eq!((w, h), (2, 2));
        assert_eq!(pixels, [255, 255, 255, 255, 255, 127, 127, 255, 10, 20, 30, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn encode_flattens_onto_the_page_colour_in_dark() {
        // A dark page: a transparent pixel is the page, half white over it is between.
        let data = [0, 0, 0, 0, 128, 128, 128, 128, 240, 239, 236, 255];
        let (_, _, pixels) = decode(&encode(&data, UVec2::new(3, 1), 12, true, [0x12, 0x13, 0x14]).unwrap().0);
        assert_eq!(pixels, [0x12, 0x13, 0x14, 255, 137, 137, 138, 255, 240, 239, 236, 255]);
    }

    #[test]
    fn encode_rejects_short_or_misaligned_readback() {
        assert!(encode(&[0; 8], UVec2::new(2, 2), 8, true, [255; 3]).is_err());
        assert!(encode(&[0; 64], UVec2::new(4, 1), 8, true, [255; 3]).is_err());
    }

    #[test]
    fn encode_flattens_straight_camera_pixels_onto_white() {
        let data = [255, 0, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0];
        let (_, _, pixels) = decode(&encode(&data, UVec2::new(3, 1), 12, false, [255; 3]).unwrap().0);
        assert_eq!(pixels, [255, 127, 127, 255, 10, 20, 30, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn pixels_report_uniform_transparent_filled_and_varied_pictures() {
        // 3×2 in rows padded to 256 bytes; the padding never counts.
        let stride = 256;
        let picture = |fill: [u8; 4], marks: &[(usize, usize, [u8; 4])]| {
            let mut data = vec![0x5A; stride * 2];
            for y in 0..2 { for x in 0..3 { data[y * stride + x * 4..][..4].copy_from_slice(&fill); } }
            for &(x, y, p) in marks { data[y * stride + x * 4..][..4].copy_from_slice(&p); }
            let (png, pixels) = encode(&data, UVec2::new(3, 2), stride, true, [255; 3]).unwrap();
            (decode(&png).2, pixels.json())
        };
        // Nothing drawn: uniform white, all transparent.
        let (_, blank) = picture([0; 4], &[]);
        assert_eq!(blank, serde_json::json!({"uniform": true, "corner": [255, 255, 255], "transparent": 1.0, "differs": 0.0, "differsBounds": null}));
        // One opaque fill is uniform too, but nothing is transparent.
        let (_, filled) = picture([10, 20, 30, 255], &[]);
        assert_eq!((&filled["uniform"], &filled["corner"], &filled["transparent"]), (&true.into(), &serde_json::json!([10, 20, 30]), &0.0.into()));
        // Two marks on a transparent ground: their box, in pixel corners.
        let (png, varied) = picture([0; 4], &[(1, 0, [0, 0, 0, 255]), (2, 1, [128, 0, 0, 128])]);
        assert_eq!(varied, serde_json::json!({"uniform": false, "corner": [255, 255, 255], "transparent": 4. / 6., "differs": 2. / 6., "differsBounds": [1, 0, 3, 2]}));
        // The image is what it was without the measurement.
        assert_eq!(png, [255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 127, 127, 255]);
        // A transparent pixel that flattens like its neighbours does not differ.
        let (_, same) = picture([255, 255, 255, 255], &[(0, 1, [0; 4])]);
        assert_eq!((&same["uniform"], &same["transparent"]), (&true.into(), &(1. / 6.).into()));
    }

    /// The `frame` an agent reads, back as numbers: pixel → composition and
    /// composition → pixel by its documented formula.
    fn read_frame(json: &serde_json::Value) -> (impl Fn(kurbo::Point) -> kurbo::Point + use<>, impl Fn(kurbo::Point) -> kurbo::Point + use<>) {
        let json: serde_json::Value = serde_json::from_str(&json.to_string()).unwrap();
        let n = |v: &serde_json::Value| v.as_f64().unwrap();
        let (ox, oy, d) = (n(&json["origin"][0]), n(&json["origin"][1]), n(&json["density"]));
        (move |p: kurbo::Point| kurbo::Point::new(ox + p.x / d, oy + p.y / d), move |c: kurbo::Point| kurbo::Point::new((c.x - ox) * d, (c.y - oy) * d))
    }

    #[test]
    fn frame_maps_pixels_by_the_transform_the_picture_is_drawn_with() {
        let id: NodeId = "#7".parse().unwrap();
        // Small and large (shrunk to fit), at the origin, far off it, negative
        // and fractional.
        let contents = [
            kurbo::Rect::new(0., 0., 300., 200.),
            kurbo::Rect::new(-412.25, 87.5, -12.75, 391.),
            kurbo::Rect::new(1234.5, -987.25, 1834.5, -587.25),
            kurbo::Rect::new(-2000., -500., 3000., 700.),
            kurbo::Rect::new(10.3, 20.7, 4010.3, 9020.7),
        ];
        for content in contents {
            let frame = Frame::new(Some(content), Crop::default()).unwrap();
            let json = frame.json(id);
            let (to_comp, to_pixel) = read_frame(&json);
            // The renderer's transform, composition px → texture px.
            let drawn = frame.layer(id).affine();
            assert_eq!(json["pixel"], "corner");
            assert_eq!(json["dims"], "2d");
            assert_eq!(json["composition"], "#7");
            assert_eq!(json["size"], serde_json::json!([frame.size.x, frame.size.y]));
            assert!(frame.size.x as f64 <= MAX_EDGE && frame.size.y as f64 <= MAX_EDGE);
            let big = content.width().max(content.height()) + 2. * PADDING > MAX_EDGE;
            assert_eq!(frame.density < 1., big, "{content:?}");
            // The region's corner is pixel [0, 0]; the content lies inside the picture.
            assert!((drawn * frame.region.origin()).distance(kurbo::Point::ZERO) < 1e-9);
            for corner in [content.origin(), kurbo::Point::new(content.x1, content.y1)] {
                let p = to_pixel(corner);
                assert!(p.x >= 0. && p.y >= 0. && p.x <= frame.size.x as f64 && p.y <= frame.size.y as f64, "{content:?} {p:?}");
            }
            // Agree with the renderer and round-trip, at pixel corners and centres.
            for (i, j) in [(0., 0.), (0.5, 0.5), (17., 3.5), (frame.size.x as f64 - 0.5, frame.size.y as f64 - 0.5), (frame.size.x as f64, frame.size.y as f64)] {
                let pixel = kurbo::Point::new(i, j);
                let comp = to_comp(pixel);
                assert!((drawn * comp).distance(pixel) < 1e-6, "{content:?} {pixel:?}");
                assert!(to_pixel(comp).distance(pixel) < 1e-6);
                assert!(to_comp(to_pixel(comp)).distance(comp) < 1e-6);
            }
            // `bounds` is what the whole picture covers: its far corner is the picture's.
            let b = &json["bounds"];
            let far = to_pixel(kurbo::Point::new(b[2].as_f64().unwrap(), b[3].as_f64().unwrap()));
            assert!(far.distance(kurbo::Point::new(frame.size.x as f64, frame.size.y as f64)) < 1e-6);
            assert_eq!(json["content"], serde_json::json!([content.x0, content.y0, content.x1, content.y1]));
        }
    }

    #[test]
    fn frame_at_one_to_one_puts_each_composition_pixel_on_one_picture_pixel() {
        let id: NodeId = "#3".parse().unwrap();
        let frame = Frame::new(Some(kurbo::Rect::new(40., 60., 140., 110.)), Crop::default()).unwrap();
        assert_eq!(frame.density, 1.);
        assert_eq!(frame.size, UVec2::new(132, 82));
        let (to_comp, _) = read_frame(&frame.json(id));
        // Pixel column 0's centre is half a px inside the padded region.
        assert_eq!(to_comp(kurbo::Point::new(0.5, 0.5)), kurbo::Point::new(24.5, 44.5));
        assert_eq!(to_comp(kurbo::Point::new(16., 16.)), kurbo::Point::new(40., 60.));
    }

    #[test]
    fn empty_frame_says_it_has_no_content() {
        let frame = Frame::new(None, Crop::default()).unwrap();
        let json = frame.json("#1".parse().unwrap());
        assert!(json["content"].is_null());
        assert_eq!(json["origin"], serde_json::json!([-PADDING, -PADDING]));
        assert_eq!(json["size"], serde_json::json!([132, 132]));
    }

    #[test]
    fn a_region_is_framed_exactly_at_its_density() {
        let id: NodeId = "#4".parse().unwrap();
        let content = Some(kurbo::Rect::new(-50., -50., 900., 900.));
        for density in [1., 2., 0.5, 3.25] {
            let crop = Crop::new(Some(vec![-10.5, 20.25, 89.5, 70.25]), Some(density)).unwrap();
            let frame = Frame::new(content, crop).unwrap();
            let json = frame.json(id);
            assert_eq!(json["region"], serde_json::json!([-10.5, 20.25, 89.5, 70.25]));
            assert_eq!(json["origin"], serde_json::json!([-10.5, 20.25]));
            assert_eq!(json["density"], density);
            assert_eq!(frame.size, UVec2::new((100. * density).ceil() as u32, (50. * density).ceil() as u32));
            // Content outside the region is still reported, not framed on.
            assert_eq!(json["content"], serde_json::json!([-50., -50., 900., 900.]));
            let (to_comp, to_pixel) = read_frame(&json);
            let drawn = frame.layer(id).affine();
            for pixel in [kurbo::Point::new(0., 0.), kurbo::Point::new(0.5, 0.5), kurbo::Point::new(33., 7.5)] {
                assert!((drawn * to_comp(pixel)).distance(pixel) < 1e-9);
                assert!(to_pixel(to_comp(pixel)).distance(pixel) < 1e-9);
            }
        }
        // No density: 1, or less to fit.
        assert_eq!(Frame::new(None, Crop::new(Some(vec![0., 0., 40., 30.]), None).unwrap()).unwrap().size, UVec2::new(40, 30));
        let wide = Frame::new(None, Crop::new(Some(vec![0., 0., 4000., 100.]), None).unwrap()).unwrap();
        assert_eq!((wide.density, wide.size), (MAX_EDGE / 4000., UVec2::new(1568, 40)));
    }

    #[test]
    fn invalid_or_oversize_requests_are_refused() {
        for region in [vec![0., 0., 10.], vec![0., 0., 10., 10., 5.], vec![10., 0., 0., 10.], vec![0., 5., 10., 5.], vec![0., 0., f64::NAN, 10.], vec![0., 0., f64::INFINITY, 10.]] {
            assert!(Crop::new(Some(region.clone()), None).is_err(), "{region:?}");
        }
        for density in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(Crop::new(None, Some(density)).is_err(), "{density}");
        }
        // 1568 px a side is allowed; one more is not.
        assert!(Crop::new(Some(vec![0., 0., 784., 100.]), Some(2.)).is_ok());
        assert!(Crop::new(Some(vec![0., 0., 784.5, 100.]), Some(2.)).unwrap_err().contains("1568"));
        // Content at a fixed density is checked as it is framed.
        let crop = Crop::new(None, Some(4.)).unwrap();
        assert!(Frame::new(Some(kurbo::Rect::new(0., 0., 100., 100.)), crop).is_ok());
        assert!(Frame::new(Some(kurbo::Rect::new(0., 0., 1000., 100.)), crop).is_err());
    }

    fn panel_view(dpr: f32, pan: Vec2, zoom: f32) -> PanelView {
        PanelView { panel: "viewer".into(), rect: crate::panels::PanelRect { x: 300. * dpr, y: 50. * dpr, w: 600. * dpr, h: 400. * dpr },
            composition: Some("#1".parse().unwrap()), dims: Dims::Two, layer: 0, pan, zoom: zoom * dpr, observes: None }
    }

    #[test]
    fn a_panel_is_framed_pixel_for_screen_pixel_at_1x_and_2x() {
        let id: NodeId = "#1".parse().unwrap();
        for dpr in [1., 2.] {
            // A fractional pan: the panel puts document space's origin on a whole pixel.
            let view = panel_view(dpr, Vec2::new(-120.4, 37.6) * dpr, 1.25);
            let frame = Frame::new(None, Crop::panel(&view, id, None).unwrap()).unwrap();
            assert_eq!(frame.density, 1.25 * dpr as f64);
            assert_eq!(frame.size, UVec2::new(600 * dpr as u32, 400 * dpr as u32));
            // Picture px (i, j) is window px (rect.x + i, rect.y + j).
            let (picture, screen) = (frame.layer(id).affine(), view.affine());
            let corner = kurbo::Vec2::new(view.rect.x as f64, view.rect.y as f64);
            for p in [kurbo::Point::new(0., 0.), kurbo::Point::new(13.5, -7.25), kurbo::Point::new(400., 250.)] {
                assert!((picture * p).distance(screen * p - corner) < 1e-6, "{dpr} {p:?}");
            }
            // The visible region round-trips through the frame an agent reads.
            let (to_comp, _) = read_frame(&frame.json(id));
            let far = to_comp(kurbo::Point::new(frame.size.x as f64, frame.size.y as f64));
            let window = view.affine() * far;
            assert!((window.x - (view.rect.x + view.rect.w) as f64).abs() < 1e-6 && (window.y - (view.rect.y + view.rect.h) as f64).abs() < 1e-6);
            // An explicit density keeps the region.
            let half = Frame::new(None, Crop::panel(&view, id, Some(0.5)).unwrap()).unwrap();
            assert_eq!((half.region, half.size), (frame.region, UVec2::new(240, 160)));
        }
        // A panel larger than the limit is shrunk to fit, unless a density is asked for.
        let big = panel_view(4., Vec2::ZERO, 1.);
        assert_eq!(Frame::new(None, Crop::panel(&big, id, None).unwrap()).unwrap().size.x, 1568);
        assert!(Crop::panel(&big, id, Some(4.)).is_err());
    }

    #[test]
    fn a_panel_must_show_that_composition_in_2d() {
        let id: NodeId = "#1".parse().unwrap();
        assert!(Crop::panel(&panel_view(1., Vec2::ZERO, 1.), "#2".parse().unwrap(), None).unwrap_err().contains("does not show"));
        let three = PanelView { dims: Dims::Three, ..panel_view(1., Vec2::ZERO, 1.) };
        assert!(Crop::panel(&three, id, None).is_err());
        let inspector = PanelView { observes: Some("other".into()), ..panel_view(1., Vec2::ZERO, 1.) };
        assert!(Crop::panel(&inspector, id, None).is_err());
        let hidden = PanelView { rect: crate::panels::PanelRect { x: 0., y: 0., w: 0., h: 0. }, ..panel_view(1., Vec2::ZERO, 1.) };
        assert!(Crop::panel(&hidden, id, None).unwrap_err().contains("not visible"));
    }

    #[test]
    fn start_crops_2d_only_and_checks_the_request_before_it_takes_a_slot() {
        use iron_document::{Actor, Store, TransactionInput, edit};
        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "composition", "id": "$f", "props": { "name": "flat", "dims": "2d" } },
            { "op": "create", "type": "composition", "id": "$w", "props": { "name": "world", "dims": "3d" } },
        ])).unwrap();
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let flat = plan.aliases["$f"];
        let mut world = World::new();
        world.insert_resource(DocumentStore(store));
        world.insert_resource(DocumentOrigin::fresh());
        world.insert_resource(Time::<()>::default());
        world.insert_resource(crate::ActivityControl::new());
        world.init_resource::<Captures>();
        world.insert_resource(PanelViews(vec![PanelView { composition: Some(flat), ..panel_view(1., Vec2::ZERO, 1.) }]));
        let region = || Some(vec![0., 0., 100., 50.]);
        // A 3D picture is unchanged, and takes no crop.
        assert!(start(&mut world, "world", None, None, None).is_ok());
        for (r, d, p) in [(region(), None, None), (None, Some(2.), None), (None, None, Some("viewer".to_string()))] {
            assert!(start(&mut world, "world", r, d, p).unwrap_err().contains("2D"));
        }
        assert!(start(&mut world, "flat", region(), Some(2.), None).is_ok());
        assert!(start(&mut world, "flat", None, None, Some("viewer".into())).is_ok());
        assert_eq!(start(&mut world, "flat", region(), None, Some("viewer".into())).unwrap_err(), "pass region or panel, not both");
        assert_eq!(start(&mut world, "flat", None, None, Some("nope".into())).unwrap_err(), "no panel named nope");
        assert!(start(&mut world, "flat", Some(vec![0., 0., 2000., 10.]), Some(1.), None).is_err());
        // Refusals took no slot: three accepted, one left.
        assert!(start(&mut world, "flat", None, None, None).is_ok());
        assert_eq!(start(&mut world, "flat", None, None, None).unwrap_err(), "too many pending pictures");
        let views: Vec<_> = world.query::<&CaptureView>().iter(&world).map(|v| (v.three, v.crop.region.is_some(), v.panel.clone())).collect();
        assert_eq!(views, [(true, false, None), (false, true, None), (false, true, Some("viewer".into())), (false, false, None)]);
    }

    #[test]
    fn unpolled_results_expire_and_never_hold_a_slot() {
        let mut captures = Captures::default();
        for ticket in 1..=4 {
            captures.results.insert(ticket, Entry { value: serde_json::json!({"ok": true}), at: 0., origin: "a".into() });
        }
        captures.results.insert(5, Entry { value: serde_json::json!({"pending": true}), at: 0., origin: "a".into() });
        captures.results.insert(6, Entry { value: serde_json::json!({"ok": true}), at: 0., origin: "b".into() });
        captures.prune(RESULT_TTL_SECS + 1., "a");
        // Finished and stale, or from another document: gone. Pending: kept.
        assert_eq!(captures.results.keys().copied().collect::<Vec<_>>(), [5]);
    }
}
