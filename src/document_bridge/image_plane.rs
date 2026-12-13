//! Imported images in 3D: a `mesh` whose `mesh.asset` is `"image"` and whose
//! typed leaves hold the content-addressed PNG's lowercase SHA-256 hex digest
//! (`mesh.image`), pixel dimensions (`mesh.image_width`, `mesh.image_height`),
//! and normalised top-left crop bounds (`mesh.crop_left`, `mesh.crop_top`,
//! `mesh.crop_right`, `mesh.crop_bottom`, with `0, 0, 1, 1` the whole image).
//!
//! No binary pixels live in the document. The host supplies verified PNG bytes
//! out of band via [`ImageAssets`] (`engine_api::image_asset`). When an image
//! mesh references a hash not yet in [`ImageAssets`], it renders nothing until
//! those bytes arrive, at which point `sync_document` invalidates and rebuilds
//! every live image mesh referencing that hash.
//!
//! The plane is centred on the node's origin in its XY plane, facing +Z.
//! The whole image's longer side is 2 world units; a crop shrinks the plane
//! to the kept part, at the same scale, so nothing stretches. It is unlit
//! (a picture looks as it does in 2D), double-sided, and keeps the PNG's
//! alpha. Its picking box is the plane, with no depth.
//!
//! Decoding is bounded ([`MAX_SIDE`], [`MAX_PIXELS`], [`MAX_PNG_BYTES`]).
//! Textures and materials are cached by hash in [`ImageAssets`] and held on
//! each entity in [`ImagePlane`], so crops, moves, undo/redo and duplicate
//! planes reuse the GPU texture without decoding again.

use std::collections::BTreeSet;

use base64::Engine;
use bevy::asset::RenderAssetUsages;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use iron_document::{LeafPath, NodeId, Store};

use crate::bevy_app::scene3d::{CurrentVolume, Shape};

/// The largest width or height decoded, px.
pub const MAX_SIDE: u32 = 4096;
/// The most pixels decoded.
pub const MAX_PIXELS: u64 = 8_000_000;
/// The largest PNG decoded, bytes (before base64).
pub const MAX_PNG_BYTES: usize = 4 * 1024 * 1024;
/// The longest base64 text a [`MAX_PNG_BYTES`] PNG encodes to.
const MAX_BASE64: usize = MAX_PNG_BYTES.div_ceil(3) * 4;

/// Whether `hash` is a valid content-addressed asset hash: 64 lowercase hex digits.
pub(crate) fn is_valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// FIPS 180-4 SHA-256 digest formatted as 64 lowercase hex characters.
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}

/// Content-addressed PNG assets supplied by the host for 3D image planes.
#[derive(Resource, Default)]
pub struct ImageAssets {
    entries: HashMap<String, AssetEntry>,
    /// Hashes whose bytes became available since the last sync; `sync_document`
    /// drains this set and rebuilds any live image meshes referencing them.
    arrived: BTreeSet<String>,
}

struct AssetEntry {
    size: UVec2,
    decoded: Option<Decoded>,
    handles: Option<(Handle<Image>, Handle<StandardMaterial>)>,
}

enum AssetState {
    Handles(Handle<Image>, Handle<StandardMaterial>),
    Decoded(Decoded),
}

impl ImageAssets {
    pub(super) fn retain_document(&mut self, store: &Store) {
        if self.entries.is_empty() { return; }
        let hashes = required_hashes(store);
        self.entries.retain(|hash, _| hashes.binary_search(hash).is_ok());
        self.arrived.retain(|hash| self.entries.contains_key(hash));
    }

    /// Verify `png_base64`'s SHA-256 matches `hash`, decode and bound-check the
    /// PNG, and store it for the renderer. Returns `(size, newly_added)`.
    pub(crate) fn insert(&mut self, hash: &str, png_base64: &str) -> Result<(UVec2, bool), String> {
        if !is_valid_hash(hash) {
            return Err("Invalid image hash: expected 64 lowercase hex characters".into());
        }
        if png_base64.len() > MAX_BASE64 {
            return Err("Expected a PNG up to 4 MiB".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(png_base64)
            .map_err(|_| "Expected base64-encoded PNG".to_owned())?;
        if bytes.len() > MAX_PNG_BYTES {
            return Err("Expected a PNG up to 4 MiB".into());
        }
        let actual = sha256_hex(&bytes);
        if actual != hash {
            return Err(format!("Image hash mismatch: expected {hash}, got {actual}"));
        }
        if let Some(existing) = self.entries.get(hash) {
            return Ok((existing.size, false));
        }
        let decoded = decode_bytes(&bytes).ok_or_else(|| "Expected a valid PNG up to 4 MiB".to_owned())?;
        let size = decoded.size;
        self.entries.insert(hash.to_owned(), AssetEntry { size, decoded: Some(decoded), handles: None });
        self.arrived.insert(hash.to_owned());
        Ok((size, true))
    }

    /// Pixel size of a supplied asset, if loaded.
    pub(crate) fn size_of(&self, hash: &str) -> Option<UVec2> {
        self.entries.get(hash).map(|entry| entry.size)
    }

    /// Mark `hash` as arrived so the next sync rebuilds referencing image meshes.
    pub(crate) fn mark_arrived(&mut self, hash: &str) {
        if self.entries.contains_key(hash) {
            self.arrived.insert(hash.to_owned());
        }
    }

    /// Whether any supplied hashes are waiting to rebuild referencing entities.
    pub(crate) fn has_arrived(&self) -> bool {
        !self.arrived.is_empty()
    }

    /// Drain newly arrived hashes for `sync_document`.
    pub(crate) fn take_arrived(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.arrived)
    }

    fn take_or_handles(&mut self, hash: &str) -> Option<AssetState> {
        let entry = self.entries.get_mut(hash)?;
        if let Some((image, material)) = &entry.handles {
            return Some(AssetState::Handles(image.clone(), material.clone()));
        }
        entry.decoded.take().map(AssetState::Decoded)
    }

    fn set_handles(&mut self, hash: &str, image: Handle<Image>, material: Handle<StandardMaterial>) {
        if let Some(entry) = self.entries.get_mut(hash) {
            entry.handles = Some((image, material));
        }
    }
}

/// What an image mesh's entity holds while it shows its image: the hash it was
/// built for, and the shared texture and material handles.
#[derive(Component, Debug)]
pub(crate) struct ImagePlane {
    pub(crate) hash: String,
    pub(crate) image: Handle<Image>,
    pub(crate) material: Handle<StandardMaterial>,
}

/// A validated image plane from the document's typed leaves: its content hash,
/// pixel dimensions, and normalised crop `[left, top, right, bottom]`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plane {
    hash: String,
    pub(crate) size: UVec2,
    pub(crate) crop: [f64; 4],
}

impl Plane {
    pub(crate) fn of(store: &Store, id: NodeId) -> Option<Plane> {
        let read = |path: &str| store.resolved(id, path.parse().expect("declared leaf"));
        let hash = read("mesh.image")?.as_str()?.to_owned();
        if !is_valid_hash(&hash) {
            return None;
        }
        let width = read("mesh.image_width")?.as_f64()?;
        let height = read("mesh.image_height")?.as_f64()?;
        if !width.is_finite()
            || !height.is_finite()
            || width.fract() != 0.0
            || height.fract() != 0.0
            || width < 1.0
            || height < 1.0
            || width > MAX_SIDE as f64
            || height > MAX_SIDE as f64
        {
            return None;
        }
        let size = UVec2::new(width as u32, height as u32);
        if !within(size) {
            return None;
        }
        let [left, top, right, bottom] = ["mesh.crop_left", "mesh.crop_top", "mesh.crop_right", "mesh.crop_bottom"]
            .map(|k| read(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN));
        let unit = |x: f64| (0.0..=1.0).contains(&x);
        if !(unit(left) && unit(top) && unit(right) && unit(bottom) && left < right && top < bottom) {
            return None;
        }
        Some(Plane { hash, size, crop: [left, top, right, bottom] })
    }

    /// Half the plane's extent: the whole image's longer side spans 2 world
    /// units, and the crop keeps its part of each side. No depth.
    fn half_size(&self) -> Vec3 {
        let longest = self.size.max_element() as f32;
        let [left, top, right, bottom] = self.crop.map(|x| x as f32);
        Vec3::new(self.size.x as f32 / longest * (right - left), self.size.y as f32 / longest * (bottom - top), 0.0)
    }

    /// Four corners, top-left clockwise, with the crop's texture coordinates.
    fn mesh(&self) -> Mesh {
        use bevy::mesh::{Indices, PrimitiveTopology};
        let Vec3 { x: w, y: h, .. } = self.half_size();
        let [left, top, right, bottom] = self.crop.map(|x| x as f32);
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-w, h, 0.0], [w, h, 0.0], [w, -h, 0.0], [-w, -h, 0.0]]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[left, top], [right, top], [right, bottom], [left, bottom]]);
        mesh.insert_indices(Indices::U32(vec![0, 3, 2, 0, 2, 1]));
        mesh
    }
}

/// A PNG's width and height from its signature and `IHDR` (always the first
/// chunk), within the bounds.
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
    size.min_element() >= 1 && size.max_element() <= MAX_SIDE && size.x as u64 * size.y as u64 <= MAX_PIXELS
}

/// A decoded image: straight RGBA8, sRGB, and how its alpha should blend.
struct Decoded {
    size: UVec2,
    rgba: Vec<u8>,
    alpha: AlphaMode,
}

fn decode_bytes(bytes: &[u8]) -> Option<Decoded> {
    let header = header_size_bytes(bytes)?;
    // The decoder's own allocations; the output buffer is ours, and bounded
    // by the header check.
    let limits = png::Limits { bytes: 16 * 1024 * 1024 };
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
    if frame.width != size.x || frame.height != size.y || frame.line_size < width * channels || frame.line_size * height > buffer.len() {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in buffer.chunks_exact(frame.line_size).take(height) {
        let row = &row[..width * channels];
        match color {
            png::ColorType::Rgba => rgba.extend_from_slice(row),
            png::ColorType::Rgb => row.chunks_exact(3).for_each(|p| rgba.extend_from_slice(&[p[0], p[1], p[2], 255])),
            png::ColorType::GrayscaleAlpha => row.chunks_exact(2).for_each(|p| rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]])),
            png::ColorType::Grayscale => row.iter().for_each(|&g| rgba.extend_from_slice(&[g, g, g, 255])),
            png::ColorType::Indexed => return None,
        }
    }
    let alpha = rgba.chunks_exact(4).map(|p| p[3]).fold(AlphaMode::Opaque, |mode, a| match (mode, a) {
        (_, 255) | (AlphaMode::Blend, _) => mode,
        (_, 0) => AlphaMode::Mask(0.5),
        _ => AlphaMode::Blend,
    });
    Some(Decoded { size, rgba, alpha })
}

/// Half an image mesh's extent before its scale, `None` while its image leaves
/// are not a valid image plane. Reads only document leaves, so it works before
/// PNG bytes are supplied and decodes no pixels.
pub(crate) fn image_half_size(store: &Store, id: NodeId) -> Option<Vec3> {
    Plane::of(store, id).map(|p| p.half_size())
}

/// Sorted, deduplicated list of valid SHA-256 image hashes required by live
/// non-session `mesh` nodes with `mesh.asset == "image"` in `store`.
pub(crate) fn required_hashes(store: &Store) -> Vec<String> {
    let doc = store.tree();
    let asset_path: LeafPath = "mesh.asset".parse().expect("declared leaf");
    let image_path: LeafPath = "mesh.image".parse().expect("declared leaf");
    let mut hashes = BTreeSet::new();
    for node in doc.live_nodes() {
        if node.id.is_session() || node.ty.name() != "mesh" {
            continue;
        }
        if store.resolved(node.id, asset_path).and_then(|v| v.as_str().map(|s| s == "image")) != Some(true) {
            continue;
        }
        if let Some(hash) = store.resolved(node.id, image_path).and_then(|v| v.as_str().map(str::to_owned))
            && is_valid_hash(&hash)
        {
            hashes.insert(hash);
        }
    }
    hashes.into_iter().collect()
}

/// Every live non-session `mesh` node with `mesh.asset == "image"` whose
/// resolved `mesh.image` is in `hashes`.
pub(crate) fn nodes_for_hashes(store: &Store, hashes: &BTreeSet<String>) -> BTreeSet<NodeId> {
    if hashes.is_empty() {
        return BTreeSet::new();
    }
    let doc = store.tree();
    let asset_path: LeafPath = "mesh.asset".parse().expect("declared leaf");
    let image_path: LeafPath = "mesh.image".parse().expect("declared leaf");
    let mut nodes = BTreeSet::new();
    for node in doc.live_nodes() {
        if node.id.is_session() || node.ty.name() != "mesh" {
            continue;
        }
        if store.resolved(node.id, asset_path).and_then(|v| v.as_str().map(|s| s == "image")) != Some(true) {
            continue;
        }
        if let Some(hash) = store.resolved(node.id, image_path)
            && hash.as_str().is_some_and(|h| hashes.contains(h))
        {
            nodes.insert(node.id);
        }
    }
    nodes
}

/// Whether any live image mesh node referencing `hash` in `DocumentStore`
/// currently lacks a matching [`ImagePlane`] on its materialised entity.
pub(crate) fn has_missing_image_entity(world: &World, hash: &str) -> bool {
    let (Some(store), Some(map)) = (world.get_resource::<super::DocumentStore>(), world.get_resource::<super::NodeMap>()) else {
        return false;
    };
    let hashes = BTreeSet::from([hash.to_owned()]);
    nodes_for_hashes(&store.0, &hashes).into_iter().any(|id| {
        map.entity(id).is_some_and(|e| world.get::<ImagePlane>(e).is_none_or(|plane| plane.hash != hash))
    })
}

/// Build an image mesh's entity from its typed image leaves and [`ImageAssets`]:
/// its picking box now, and its mesh, texture and material when the commands
/// apply, reusing the texture and material while the hash is unchanged. An
/// invalid image or an image whose asset has not arrived yet loses its mesh
/// and box.
pub(super) fn build(store: &Store, id: NodeId, ec: &mut EntityCommands) {
    let Some(plane) = Plane::of(store, id) else {
        ec.remove::<(Mesh3d, Shape, CurrentVolume, ImagePlane)>();
        return;
    };
    ec.insert(Shape::Box(Cuboid::from_size(plane.half_size() * 2.0), Vec3::ZERO));
    ec.queue(move |mut entity: EntityWorldMut| {
        let kept = entity
            .get::<ImagePlane>()
            .filter(|old| old.hash == plane.hash)
            .map(|old| (old.image.clone(), old.material.clone()));
        let handles = match kept {
            Some(handles) => Some(handles),
            None => entity.world_scope(|world| {
                if !world.contains_resource::<Assets<Image>>() || !world.contains_resource::<Assets<StandardMaterial>>() {
                    return None;
                }
                let Some(state) = world.get_resource_mut::<ImageAssets>()?.take_or_handles(&plane.hash) else {
                    if let Some(events) = world.get_resource::<crate::host_events::HostEvents>() {
                        events.push(crate::host_events::EngineEvent::ImageNeeded { hash: plane.hash.clone() });
                    }
                    return None;
                };
                match state {
                    AssetState::Handles(image, material) => Some((image, material)),
                    AssetState::Decoded(decoded) => {
                        let image = Image::new(
                            Extent3d { width: decoded.size.x, height: decoded.size.y, depth_or_array_layers: 1 },
                            TextureDimension::D2,
                            decoded.rgba,
                            TextureFormat::Rgba8UnormSrgb,
                            RenderAssetUsages::RENDER_WORLD,
                        );
                        let image = world.resource_mut::<Assets<Image>>().add(image);
                        let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
                            base_color: Color::WHITE,
                            base_color_texture: Some(image.clone()),
                            alpha_mode: decoded.alpha,
                            unlit: true,
                            double_sided: true,
                            cull_mode: None,
                            ..default()
                        });
                        world.resource_mut::<ImageAssets>().set_handles(&plane.hash, image.clone(), material.clone());
                        Some((image, material))
                    }
                }
            }),
        };
        let Some((image, material)) = handles else {
            entity.remove::<(Mesh3d, Shape, CurrentVolume, ImagePlane)>();
            return;
        };
        let mesh = entity.world_scope(|world| world.resource_mut::<Assets<Mesh>>().add(plane.mesh()));
        entity.insert((
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            ImagePlane { hash: plane.hash, image, material },
        ));
    });
}

/// A mesh that stops being an image gets the shared material back (its
/// colour, if any, is assigned after) and drops its texture.
pub(super) fn clear(ec: &mut EntityCommands, material: &Handle<StandardMaterial>) {
    let material = material.clone();
    ec.queue(move |mut entity: EntityWorldMut| {
        if entity.take::<ImagePlane>().is_some() {
            entity.insert(MeshMaterial3d(material));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use iron_document::{Actor, Op, Slot, TransactionInput, Value, edit};

    /// A PNG of `size` in `color`, every pixel's channels from `pixel(i)`.
    fn png_bytes(size: UVec2, color: png::ColorType, pixel: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, size.x, size.y);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data: Vec<u8> = (0..(size.x * size.y) as usize).flat_map(&pixel).collect();
            writer.write_image_data(&data).unwrap();
        }
        bytes
    }

    fn png_b64_and_hash(size: UVec2, color: png::ColorType, pixel: impl Fn(usize) -> Vec<u8>) -> (String, String) {
        let bytes = png_bytes(size, color, pixel);
        let hash = sha256_hex(&bytes);
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        (hash, b64)
    }

    fn store_with_image() -> (Store, NodeId) {
        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
            { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": { "name": "m", "mesh.asset": "image", "fill.color": "#00ff00", "transform3d.pos": [0, 0, 0] } },
        ])).unwrap();
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        (store, plan.aliases["$m"])
    }

    fn set(store: &mut Store, id: NodeId, path: &str, value: Value) {
        store.apply(TransactionInput {
            label: "s".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
            ops: vec![Op::Set { id, path: path.parse().unwrap(), slot: Slot::Const(value) }],
        }).unwrap();
    }

    fn set_image(store: &mut Store, id: NodeId, hash: &str, size: UVec2, [left, top, right, bottom]: [f64; 4]) {
        let ops = [
            ("mesh.image", Value::Str(hash.to_owned())),
            ("mesh.image_width", Value::Number(size.x as f64)),
            ("mesh.image_height", Value::Number(size.y as f64)),
            ("mesh.crop_left", Value::Number(left)),
            ("mesh.crop_top", Value::Number(top)),
            ("mesh.crop_right", Value::Number(right)),
            ("mesh.crop_bottom", Value::Number(bottom)),
        ]
        .into_iter()
        .map(|(path, value)| Op::Set { id, path: path.parse().unwrap(), slot: Slot::Const(value) })
        .collect();
        store.apply(TransactionInput { label: "img".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false, ops }).unwrap();
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 55, 56, 64-byte padding boundaries
        assert_eq!(sha256_hex(&[b'a'; 55]), "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318");
        assert_eq!(sha256_hex(&[b'a'; 56]), "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a");
        assert_eq!(sha256_hex(&[b'a'; 64]), "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb");
    }

    #[test]
    fn half_size_fits_the_longer_side_and_crops_without_stretching() {
        let (mut store, id) = store_with_image();
        assert_eq!(image_half_size(&store, id), None);
        let hash = sha256_hex(b"example");
        let cases = [
            (UVec2::new(40, 20), [0.0, 0.0, 1.0, 1.0], Vec3::new(1.0, 0.5, 0.0)),
            (UVec2::new(10, 30), [0.0, 0.0, 1.0, 1.0], Vec3::new(1.0 / 3.0, 1.0, 0.0)),
            (UVec2::new(40, 20), [0.25, 0.0, 0.75, 0.5], Vec3::new(0.5, 0.25, 0.0)),
            (UVec2::new(10, 30), [0.0, 0.5, 1.0, 1.0], Vec3::new(1.0 / 3.0, 0.5, 0.0)),
        ];
        for (size, crop, half) in cases {
            set_image(&mut store, id, &hash, size, crop);
            assert!(image_half_size(&store, id).unwrap().abs_diff_eq(half, 1e-6), "{crop:?}");
        }
        for crop in [[0.5, 0.0, 0.5, 1.0], [0.0, 0.6, 1.0, 0.4], [-0.1, 0.0, 1.0, 1.0], [0.0, 0.0, 1.0, 1.5], [0.0, f64::NAN, 1.0, 1.0]] {
            set_image(&mut store, id, &hash, UVec2::new(40, 20), crop);
            assert_eq!(image_half_size(&store, id), None, "{crop:?}");
        }
        // Invalid hash or dimensions.
        set_image(&mut store, id, "not-a-hash", UVec2::new(40, 20), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(image_half_size(&store, id), None);
        set_image(&mut store, id, &hash, UVec2::new(0, 20), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(image_half_size(&store, id), None);
        set_image(&mut store, id, &hash, UVec2::new(MAX_SIDE + 1, 1), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(image_half_size(&store, id), None);
        set_image(&mut store, id, &hash, UVec2::new(40, 20), [0.0, 0.0, 1.0, 1.0]);
        set(&mut store, id, "mesh.image_width", Value::Number(40.5));
        assert_eq!(image_half_size(&store, id), None);
    }

    #[test]
    fn decode_is_bounded_and_expands_every_colour_type_to_rgba() {
        let rgba = decode_bytes(&png_bytes(UVec2::new(2, 1), png::ColorType::Rgba, |i| vec![10, 20, 30, [255, 128][i]])).unwrap();
        assert_eq!((rgba.size, rgba.rgba, rgba.alpha), (UVec2::new(2, 1), vec![10, 20, 30, 255, 10, 20, 30, 128], AlphaMode::Blend));
        let gray = decode_bytes(&png_bytes(UVec2::new(2, 1), png::ColorType::Grayscale, |i| vec![[7, 9][i]])).unwrap();
        assert_eq!((gray.rgba, gray.alpha), (vec![7, 7, 7, 255, 9, 9, 9, 255], AlphaMode::Opaque));
        let cutout = decode_bytes(&png_bytes(UVec2::new(2, 1), png::ColorType::GrayscaleAlpha, |i| vec![50, [0, 255][i]])).unwrap();
        assert_eq!((cutout.rgba, cutout.alpha), (vec![50, 50, 50, 0, 50, 50, 50, 255], AlphaMode::Mask(0.5)));
        let rgb = decode_bytes(&png_bytes(UVec2::new(3, 2), png::ColorType::Rgb, |i| vec![i as u8, 0, 0])).unwrap();
        assert_eq!(rgb.rgba.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);

        // Bounds: a side, the pixel count, the PNG's length; and a header that lies about the size.
        let blank = |size| png_bytes(size, png::ColorType::Grayscale, |_| vec![0]);
        assert!(decode_bytes(&blank(UVec2::new(MAX_SIDE + 1, 1))).is_none());
        assert!(header_size_bytes(&blank(UVec2::new(MAX_SIDE, 1))).is_some());
        assert!(!within(UVec2::new(MAX_SIDE, MAX_SIDE)));
        assert!(within(UVec2::new(MAX_SIDE, 1953)));
        assert!(!within(UVec2::new(MAX_SIDE, 1954)));
        let mut bytes = blank(UVec2::new(4, 4));
        bytes[19] = 5; // IHDR width 4 -> 5, so the CRC no longer matches
        assert!(decode_bytes(&bytes).is_none());
    }

    #[test]
    fn image_assets_verifies_hash_and_rejects_invalid_inputs() {
        let mut assets = ImageAssets::default();
        let (hash, b64) = png_b64_and_hash(UVec2::new(4, 2), png::ColorType::Rgb, |_| vec![1, 2, 3]);
        assert!(assets.insert("short", &b64).is_err());
        assert!(assets.insert(&hash.to_uppercase(), &b64).is_err());
        assert!(assets.insert(&"0".repeat(64), &b64).is_err());
        assert!(assets.insert(&hash, "not-base64!!!").is_err());

        let (size, added) = assets.insert(&hash, &b64).unwrap();
        assert_eq!((size, added), (UVec2::new(4, 2), true));
        assert_eq!(assets.size_of(&hash), Some(UVec2::new(4, 2)));
        assert!(assets.has_arrived());
        assert_eq!(assets.take_arrived(), BTreeSet::from([hash.clone()]));
        assert!(!assets.has_arrived());

        // Re-inserting verified identical bytes is idempotent without re-decoding.
        let (size2, added2) = assets.insert(&hash, &b64).unwrap();
        assert_eq!((size2, added2), (UVec2::new(4, 2), false));
        assert!(!assets.has_arrived());

        // Corrupt bytes for a cached hash are still rejected.
        let (_, other_b64) = png_b64_and_hash(UVec2::new(2, 2), png::ColorType::Rgb, |_| vec![9, 9, 9]);
        assert!(assets.insert(&hash, &other_b64).is_err());
    }

    #[test]
    fn plane_mesh_is_centred_faces_z_and_maps_the_crop() {
        let plane = Plane { hash: "0".repeat(64), size: UVec2::new(200, 100), crop: [0.25, 0.0, 0.75, 0.5] };
        let mesh = plane.mesh();
        let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        assert_eq!(positions, &[[-0.5, 0.25, 0.0], [0.5, 0.25, 0.0], [0.5, -0.25, 0.0], [-0.5, -0.25, 0.0]]);
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("uvs") };
        assert_eq!(uvs, &[[0.25, 0.0], [0.75, 0.0], [0.75, 0.5], [0.25, 0.5]]);
        for triangle in mesh.triangles().unwrap() {
            let [a, b, c] = triangle.vertices;
            assert!((b - a).cross(c - a).z > 0.0, "counter-clockwise from +Z");
        }
    }

    #[test]
    fn reconcile_builds_reuses_shares_invalidates_and_drops_the_image() {
        use super::super::materialize::{MeshMaterials, Modes, assign_mesh_materials, mesh_rebuilds, reconcile, setup_mesh_assets};
        use super::super::{CompositionLayers, Drawables, NodeMap};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::ecs::world::CommandQueue;

        let (mut store, id) = store_with_image();
        let (photo_hash, photo_b64) = png_b64_and_hash(UVec2::new(4, 2), png::ColorType::Rgba, |i| vec![255, 0, 0, if i == 0 { 0 } else { 200 }]);
        set_image(&mut store, id, &photo_hash, UVec2::new(4, 2), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(required_hashes(&store), vec![photo_hash.clone()]);

        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<MeshMaterials>();
        world.init_resource::<ImageAssets>();
        world.run_system_once(setup_mesh_assets).unwrap();
        let (mut map, mut layers, mut drawables) = (NodeMap::default(), CompositionLayers::default(), Drawables::default());
        let mut run = |world: &mut World, store: &Store, ids: BTreeSet<NodeId>, rebuild: BTreeSet<NodeId>| {
            let assets = world.remove_resource::<super::super::MeshAssets>().unwrap();
            let mut queue = CommandQueue::default();
            let mut commands = Commands::new(&mut queue, world);
            reconcile(store, &ids, &rebuild, &mut map, &mut layers, &mut commands, &assets, &mut drawables, &Modes::default());
            queue.apply(world);
            world.insert_resource(assets);
            world.run_system_once(assign_mesh_materials).unwrap();
            map.entity(*ids.first().unwrap()).unwrap()
        };

        // Before bytes arrive: entity exists, no mesh/box/ImagePlane yet.
        let e = run(&mut world, &store, BTreeSet::from([id]), BTreeSet::from([id]));
        assert!(world.get::<Mesh3d>(e).is_none() && world.get::<Shape>(e).is_none() && world.get::<ImagePlane>(e).is_none());

        // Bytes arrive: `arrived` names `photo_hash`, `nodes_for_hashes` invalidates `id`.
        world.resource_mut::<ImageAssets>().insert(&photo_hash, &photo_b64).unwrap();
        let arrived = world.resource_mut::<ImageAssets>().take_arrived();
        let invalidated = nodes_for_hashes(&store, &arrived);
        assert_eq!(invalidated, BTreeSet::from([id]));
        let e = run(&mut world, &store, invalidated.clone(), invalidated);

        let plane = world.get::<ImagePlane>(e).unwrap();
        let (image, material) = (plane.image.clone(), plane.material.clone());
        assert_eq!(plane.hash, photo_hash);
        assert_eq!(world.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0, material, "the colour does not replace the image");
        assert!(world.get::<super::super::MeshColor>(e).is_none());
        let m = world.resource::<Assets<StandardMaterial>>().get(&material).unwrap();
        assert!(m.unlit && m.double_sided && m.cull_mode.is_none() && m.alpha_mode == AlphaMode::Blend);
        assert_eq!(m.base_color_texture.as_ref(), Some(&image));
        assert_eq!(world.resource::<Assets<Image>>().get(&image).unwrap().size(), UVec2::new(4, 2));
        let Shape::Box(bounds, centre) = world.get::<Shape>(e).unwrap().clone();
        assert_eq!((bounds.half_size, centre), (Vec3::new(1.0, 0.5, 0.0), Vec3::ZERO));
        let first_mesh = world.get::<Mesh3d>(e).unwrap().0.clone();

        // A crop leaf edit triggers `mesh_rebuilds`, rebuilds the mesh and box, keeping the texture.
        let _ = store.take_changes();
        set(&mut store, id, "mesh.crop_left", Value::Number(0.5));
        let rebuild = mesh_rebuilds(&store.take_changes());
        assert!(rebuild.contains(&id));
        let e = run(&mut world, &store, BTreeSet::from([id]), rebuild);
        let plane = world.get::<ImagePlane>(e).unwrap();
        assert_eq!((&plane.image, &plane.material), (&image, &material));
        assert_ne!(world.get::<Mesh3d>(e).unwrap().0, first_mesh);
        let Shape::Box(bounds, _) = world.get::<Shape>(e).unwrap().clone();
        assert_eq!(bounds.half_size, Vec3::new(0.5, 0.5, 0.0));

        // A second node with the same hash shares the cached GPU texture and material.
        let comp = store.tree().parent_of(id).unwrap();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "mesh", "in": comp.to_string(), "id": "$m2", "props": {
                "name": "m2", "mesh.asset": "image", "mesh.image": photo_hash, "mesh.image_width": 4, "mesh.image_height": 2
            } }
        ])).unwrap();
        store.apply(TransactionInput { label: "m2".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let id2 = plan.aliases["$m2"];
        let e2 = run(&mut world, &store, BTreeSet::from([id2]), BTreeSet::from([id2]));
        let plane2 = world.get::<ImagePlane>(e2).unwrap();
        assert_eq!((&plane2.image, &plane2.material), (&image, &material));

        // A move keeps everything.
        set(&mut store, id, "transform3d.pos", Value::Vec3([1.0, 2.0, 3.0]));
        let mesh = world.get::<Mesh3d>(e).unwrap().0.clone();
        let e = run(&mut world, &store, BTreeSet::from([id]), BTreeSet::new());
        assert_eq!(world.get::<Mesh3d>(e).unwrap().0, mesh);
        assert_eq!(world.get::<ImagePlane>(e).unwrap().image, image);

        // Another hash decodes once its bytes are supplied.
        let (other_hash, other_b64) = png_b64_and_hash(UVec2::new(2, 2), png::ColorType::Rgb, |_| vec![0, 0, 255]);
        world.resource_mut::<ImageAssets>().insert(&other_hash, &other_b64).unwrap();
        let _ = world.resource_mut::<ImageAssets>().take_arrived();
        set_image(&mut store, id, &other_hash, UVec2::new(2, 2), [0.0, 0.0, 1.0, 1.0]);
        let e = run(&mut world, &store, BTreeSet::from([id]), BTreeSet::from([id]));
        let plane = world.get::<ImagePlane>(e).unwrap();
        assert_ne!(plane.image, image);
        assert_eq!(world.resource::<Assets<StandardMaterial>>().get(&plane.material).unwrap().alpha_mode, AlphaMode::Opaque);

        // An invalid crop has no mesh and no box.
        set(&mut store, id, "mesh.crop_right", Value::Number(0.0));
        let e = run(&mut world, &store, BTreeSet::from([id]), BTreeSet::from([id]));
        assert!(world.get::<Mesh3d>(e).is_none() && world.get::<Shape>(e).is_none() && world.get::<ImagePlane>(e).is_none());

        // Fixing the crop restores using cached handles; switching to cube restores colour.
        set(&mut store, id, "mesh.crop_right", Value::Number(1.0));
        run(&mut world, &store, BTreeSet::from([id]), BTreeSet::from([id]));
        assert!(world.get::<ImagePlane>(e).is_some());
        set(&mut store, id, "mesh.asset", Value::Str("cube".into()));
        let e = run(&mut world, &store, BTreeSet::from([id]), BTreeSet::from([id]));
        assert!(world.get::<ImagePlane>(e).is_none());
        assert!(world.get::<super::super::MeshColor>(e).is_some());
        let m = world.resource::<Assets<StandardMaterial>>().get(&world.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0).unwrap();
        assert!(m.base_color_texture.is_none() && !m.unlit);
    }
}
