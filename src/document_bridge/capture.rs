//! Temporary content-only views and asynchronous GPU readback for agent vision.
use bevy::prelude::*;
use bevy::render::gpu_readback::{ReadbackComplete, ReadbackOnce};
use base64::Engine;
use iron_document::{NodeId, composition::{self, Dims}};
use std::collections::BTreeMap;
use super::{DocumentStore, DocumentOrigin, SpatialScene, planes::PlaneLayer};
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
const MAX_EDGE: f64 = 1568.;
/// A 3D picture's size, px: 4:3, and small enough that its PNG stays under
/// the size limit whatever it shows.
const VIEW_3D: UVec2 = UVec2::new(800, 600);
/// Frames a free-running 3D view may keep re-rendering before it is read
/// anyway: its version never holds still.
const LIVE_FRAMES: u32 = 30;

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
    ticket: u64,
    pub(super) source: NodeId,
    /// A 3D picture's camera node; none: the derived default view.
    pub(super) camera: Option<NodeId>,
    three: bool,
    origin: String,
    frames: u32,
    /// Frames since `frame` last changed.
    still: u32,
    /// A 2D picture's framing as last drawn; the one its pixels are read with.
    frame: Frame,
    size: UVec2,
    stride: usize,
    reading: bool,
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
        if !self.three { return self.frame.json(self.source); }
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

pub fn start(world: &mut World, source: &str) -> Result<u64, String> {
    let store = world.resource::<DocumentStore>();
    let doc = store.0.tree();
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
    let origin = world.resource::<DocumentOrigin>().0.clone();
    let now = world.resource::<Time>().elapsed_secs_f64();
    let mut captures = world.resource_mut::<Captures>();
    captures.prune(now, &origin);
    if captures.results.values().filter(|e| e.pending()).count() >= MAX_PENDING { return Err("too many pending pictures".into()); }
    captures.next += 1;
    let ticket = captures.next;
    captures.results.insert(ticket, Entry { value: serde_json::json!({"pending": true}), at: now, origin: origin.clone() });
    world.spawn(CaptureView { ticket, source: id, camera, three, origin, frames: 0, still: 0, frame: Frame::ZERO, size: UVec2::ONE, stride: 0, reading: false, textures: Vec::new() });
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
    /// The content, padded: what the picture is framed on. Its top-left
    /// corner is pixel `[0, 0]`.
    region: kurbo::Rect,
    /// Picture px per composition px: 1, or less to fit `MAX_EDGE`.
    density: f64,
    /// The picture's width and height, px: the region's, rounded up.
    size: UVec2,
}
impl Frame {
    const ZERO: Frame = Frame { content: None, region: kurbo::Rect::ZERO, density: 1., size: UVec2::ONE };

    /// Frame `content` (composition px): padded, at the density that fits
    /// it in `MAX_EDGE`.
    fn new(content: Option<kurbo::Rect>) -> Frame {
        let region = content.unwrap_or(kurbo::Rect::new(0., 0., 100., 100.)).inflate(PADDING, PADDING);
        let density = (MAX_EDGE / region.width().max(region.height())).min(1.);
        let size = UVec2::new((region.width() * density).ceil().max(1.) as u32, (region.height() * density).ceil().max(1.) as u32);
        Frame { content, region, density, size }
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
fn framing(spatial: &SpatialScene, source: NodeId) -> Frame {
    Frame::new(super::nest::content_bounds(spatial, source))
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
    mut captures: ResMut<Captures>, mut active: ResMut<crate::ActivityControl>,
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
        if capture.frames > 600 || gone || capture.origin != origin.0 || !captures.results.contains_key(&capture.ticket) {
            let error = if gone { "the composition no longer exists" } else { "picture capture expired or document changed" };
            captures.finish(capture.ticket, serde_json::json!({"ok": false, "error": error}), now);
            commands.entity(entity).despawn();
            continue;
        }
        if capture.reading { continue; }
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
        let frame = framing(&spatial, capture.source);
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
        if capture.frames == 1 || frame != capture.frame {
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
    // Vello's 2D texture is premultiplied; a 3D camera's is straight.
    let result = encode(&event.data, view.size, view.stride, !view.three)
        .map(|data| serde_json::json!({"ok": true, "node": view.source.to_string(), "frame": view.frame_json(),
            "image": {"name": format!("{} composition", view.source), "mediaType": "image/png", "data": data}}))
        .unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error}));
    captures.finish(view.ticket, result, time.elapsed_secs_f64());
    commands.entity(event.entity).despawn();
}

fn encode(data: &[u8], size: UVec2, stride: usize, premultiplied: bool) -> Result<String, String> {
    let width = size.x as usize * 4;
    if stride < width || data.len() < stride * size.y as usize { return Err("incomplete GPU picture".into()); }
    let mut pixels = Vec::with_capacity(width * size.y as usize);
    for row in data.chunks(stride).take(size.y as usize) {
        for p in row[..width].chunks_exact(4) {
            // Flattened onto neutral white. Both textures hold sRGB-encoded
            // bytes (`Rgba8Unorm` from Vello, `Rgba8UnormSrgb` from a camera).
            let (alpha, white) = (p[3] as u16, 255 - p[3]);
            let flat = |c: u8| if premultiplied { c.saturating_add(white) } else { ((c as u16 * alpha + 127) / 255) as u8 + white };
            pixels.extend_from_slice(&[flat(p[0]), flat(p[1]), flat(p[2]), 255]);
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
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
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
        let (w, h, pixels) = decode(&encode(&data, UVec2::new(2, 2), stride, true).unwrap());
        assert_eq!((w, h), (2, 2));
        assert_eq!(pixels, [255, 255, 255, 255, 255, 127, 127, 255, 10, 20, 30, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn encode_rejects_short_or_misaligned_readback() {
        assert!(encode(&[0; 8], UVec2::new(2, 2), 8, true).is_err());
        assert!(encode(&[0; 64], UVec2::new(4, 1), 8, true).is_err());
    }

    #[test]
    fn encode_flattens_straight_camera_pixels_onto_white() {
        let data = [255, 0, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0];
        let (_, _, pixels) = decode(&encode(&data, UVec2::new(3, 1), 12, false).unwrap());
        assert_eq!(pixels, [255, 127, 127, 255, 10, 20, 30, 255, 255, 255, 255, 255]);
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
            let frame = Frame::new(Some(content));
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
        let frame = Frame::new(Some(kurbo::Rect::new(40., 60., 140., 110.)));
        assert_eq!(frame.density, 1.);
        assert_eq!(frame.size, UVec2::new(132, 82));
        let (to_comp, _) = read_frame(&frame.json(id));
        // Pixel column 0's centre is half a px inside the padded region.
        assert_eq!(to_comp(kurbo::Point::new(0.5, 0.5)), kurbo::Point::new(24.5, 44.5));
        assert_eq!(to_comp(kurbo::Point::new(16., 16.)), kurbo::Point::new(40., 60.));
    }

    #[test]
    fn empty_frame_says_it_has_no_content() {
        let frame = Frame::new(None);
        let json = frame.json("#1".parse().unwrap());
        assert!(json["content"].is_null());
        assert_eq!(json["origin"], serde_json::json!([-PADDING, -PADDING]));
        assert_eq!(json["size"], serde_json::json!([132, 132]));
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
