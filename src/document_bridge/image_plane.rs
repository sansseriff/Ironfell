//! Imported images in 3D: a `mesh` whose `mesh.asset` is `image` and whose
//! `mesh.geometry` is `record("image", png, left, top, right, bottom)`. The
//! PNG is raw base64; the crop is normalised, from the top-left, with
//! `0, 0, 1, 1` the whole image.
//!
//! The plane is centred on the node's origin in its XY plane, facing +Z.
//! The whole image's longer side is 2 world units; a crop shrinks the plane
//! to the kept part, at the same scale, so nothing stretches. It is unlit
//! (a picture looks as it does in 2D), double-sided, and keeps the PNG's
//! alpha. Its picking box is the plane, with no depth.
//!
//! Decoding is bounded ([`MAX_SIDE`], [`MAX_PIXELS`], [`MAX_PNG_BYTES`]): an
//! image past any bound, or that fails to decode, has no mesh. An entity
//! keeps its texture and material in [`ImagePlane`] while its PNG is the
//! same, so a crop or a move never decodes again; the handles go with the
//! component, so the assets are freed when the node changes asset or goes.

use base64::Engine;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use iron_document::{NodeId, Store, Value};

use crate::bevy_app::scene3d::{CurrentVolume, Shape};

/// The largest width or height decoded, px.
pub const MAX_SIDE: u32 = 4096;
/// The most pixels decoded.
pub const MAX_PIXELS: u64 = 8_000_000;
/// The largest PNG decoded, bytes (before base64).
pub const MAX_PNG_BYTES: usize = 4 * 1024 * 1024;
/// The longest base64 text a [`MAX_PNG_BYTES`] PNG encodes to.
const MAX_BASE64: usize = MAX_PNG_BYTES.div_ceil(3) * 4;

/// What an image mesh's entity holds while it shows its image: the
/// geometry it was built from (shared with the store, so the PNG text is
/// not copied), and the texture and material made from that PNG.
#[derive(Component, Debug)]
pub(crate) struct ImagePlane {
    source: Value,
    pub(crate) image: Handle<Image>,
    pub(crate) material: Handle<StandardMaterial>,
}

/// A validated image geometry: the PNG's size, from its header, and the crop
/// as `[left, top, right, bottom]`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plane {
    size: UVec2,
    crop: [f32; 4],
}

impl Plane {
    fn of(geometry: &Value) -> Option<Plane> {
        let Value::Record { shape, .. } = geometry else { return None };
        if shape.kind() != "image" {
            return None;
        }
        let size = header_size(geometry.field("png")?.as_str()?)?;
        let [left, top, right, bottom] = ["left", "top", "right", "bottom"].map(|k| geometry.field(k).and_then(Value::as_f64).unwrap_or(f64::NAN));
        let unit = |x: f64| (0.0..=1.0).contains(&x);
        if !(unit(left) && unit(top) && unit(right) && unit(bottom) && left < right && top < bottom) {
            return None;
        }
        Some(Plane { size, crop: [left, top, right, bottom].map(|x| x as f32) })
    }

    /// Half the plane's extent: the whole image's longer side spans 2 world
    /// units, and the crop keeps its part of each side. No depth.
    fn half_size(&self) -> Vec3 {
        let longest = self.size.max_element() as f32;
        let [left, top, right, bottom] = self.crop;
        Vec3::new(self.size.x as f32 / longest * (right - left), self.size.y as f32 / longest * (bottom - top), 0.0)
    }

    /// Four corners, top-left clockwise, with the crop's texture coordinates.
    fn mesh(&self) -> Mesh {
        use bevy::mesh::{Indices, PrimitiveTopology};
        let Vec3 { x: w, y: h, .. } = self.half_size();
        let [left, top, right, bottom] = self.crop;
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-w, h, 0.0], [w, h, 0.0], [w, -h, 0.0], [-w, -h, 0.0]]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[left, top], [right, top], [right, bottom], [left, bottom]]);
        mesh.insert_indices(Indices::U32(vec![0, 3, 2, 0, 2, 1]));
        mesh
    }
}

/// A PNG's width and height from its signature and `IHDR` (always the first
/// chunk), within the bounds; only the first 33 bytes are decoded.
pub(crate) fn header_size(base64: &str) -> Option<UVec2> {
    if base64.len() > MAX_BASE64 || base64.len() < 44 {
        return None;
    }
    let head = base64::engine::general_purpose::STANDARD.decode(&base64.as_bytes()[..44]).ok()?;
    if head[..8] != [137, 80, 78, 71, 13, 10, 26, 10] || &head[12..16] != b"IHDR" {
        return None;
    }
    let be = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().expect("four bytes"));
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

fn decode(base64: &str) -> Option<Decoded> {
    let header = header_size(base64)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(base64).ok()?;
    if bytes.len() > MAX_PNG_BYTES {
        return None;
    }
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

/// Half an image mesh's extent before its scale, `None` while its geometry
/// is not a valid image (which then draws nothing). From the PNG's header,
/// so it decodes no pixels.
pub(crate) fn image_half_size(store: &Store, id: NodeId) -> Option<Vec3> {
    Plane::of(&store.resolved(id, "mesh.geometry".parse().expect("declared leaf"))?).map(|p| p.half_size())
}

/// Build an image mesh's entity from its geometry: its picking box now, and
/// its mesh, texture and material when the commands apply, reusing the
/// texture and material while the PNG is unchanged. An invalid image loses
/// its mesh and box.
pub(super) fn build(store: &Store, id: NodeId, ec: &mut EntityCommands) {
    let geometry = store.resolved(id, "mesh.geometry".parse().expect("declared leaf"));
    let Some((plane, geometry)) = geometry.and_then(|g| Some((Plane::of(&g)?, g))) else {
        ec.remove::<(Mesh3d, Shape, CurrentVolume, ImagePlane)>();
        return;
    };
    ec.insert(Shape::Box(Cuboid::from_size(plane.half_size() * 2.0), Vec3::ZERO));
    ec.queue(move |mut entity: EntityWorldMut| {
        // The same text, shared or equal: a crop's record usually copies it.
        let kept = entity.get::<ImagePlane>().filter(|old| {
            let (a, b) = (old.source.field("png").and_then(Value::as_str), geometry.field("png").and_then(Value::as_str));
            matches!((a, b), (Some(a), Some(b)) if std::ptr::eq(a, b) || a == b)
        }).map(|old| (old.image.clone(), old.material.clone()));
        let handles = match kept {
            Some(handles) => Some(handles),
            None => geometry.field("png").and_then(Value::as_str).and_then(decode).map(|decoded| {
                entity.world_scope(|world| {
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
                    (image, material)
                })
            }),
        };
        let Some((image, material)) = handles else {
            entity.remove::<(Mesh3d, Shape, CurrentVolume, ImagePlane)>();
            return;
        };
        let mesh = entity.world_scope(|world| world.resource_mut::<Assets<Mesh>>().add(plane.mesh()));
        entity.insert((Mesh3d(mesh), MeshMaterial3d(material.clone()), ImagePlane { source: geometry, image, material }));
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
    use iron_document::{Actor, Op, Slot, TransactionInput, edit};

    /// A PNG of `size` in `color`, every pixel's channels from `pixel(i)`.
    fn png(size: UVec2, color: png::ColorType, pixel: impl Fn(usize) -> Vec<u8>) -> String {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, size.x, size.y);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data: Vec<u8> = (0..(size.x * size.y) as usize).flat_map(&pixel).collect();
            writer.write_image_data(&data).unwrap();
        }
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    fn geometry(png: &str, [left, top, right, bottom]: [f64; 4]) -> Value {
        Value::record("image", [
            ("png", Value::Str(png.to_owned())),
            ("left", Value::Number(left)),
            ("top", Value::Number(top)),
            ("right", Value::Number(right)),
            ("bottom", Value::Number(bottom)),
        ])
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

    #[test]
    fn half_size_fits_the_longer_side_and_crops_without_stretching() {
        let (mut store, id) = store_with_image();
        assert_eq!(image_half_size(&store, id), None);
        let wide = png(UVec2::new(40, 20), png::ColorType::Rgb, |_| vec![1, 2, 3]);
        let tall = png(UVec2::new(10, 30), png::ColorType::Rgb, |_| vec![1, 2, 3]);
        let cases = [
            (&wide, [0.0, 0.0, 1.0, 1.0], Vec3::new(1.0, 0.5, 0.0)),
            (&tall, [0.0, 0.0, 1.0, 1.0], Vec3::new(1.0 / 3.0, 1.0, 0.0)),
            (&wide, [0.25, 0.0, 0.75, 0.5], Vec3::new(0.5, 0.25, 0.0)),
            (&tall, [0.0, 0.5, 1.0, 1.0], Vec3::new(1.0 / 3.0, 0.5, 0.0)),
        ];
        for (png, crop, half) in cases {
            set(&mut store, id, "mesh.geometry", geometry(png, crop));
            assert!(image_half_size(&store, id).unwrap().abs_diff_eq(half, 1e-6), "{crop:?}");
        }
        for crop in [[0.5, 0.0, 0.5, 1.0], [0.0, 0.6, 1.0, 0.4], [-0.1, 0.0, 1.0, 1.0], [0.0, 0.0, 1.0, 1.5], [0.0, f64::NAN, 1.0, 1.0]] {
            set(&mut store, id, "mesh.geometry", geometry(&wide, crop));
            assert_eq!(image_half_size(&store, id), None, "{crop:?}");
        }
        set(&mut store, id, "mesh.geometry", geometry("not a png at all, just some text that is long", [0.0, 0.0, 1.0, 1.0]));
        assert_eq!(image_half_size(&store, id), None);
        set(&mut store, id, "mesh.geometry", Value::record("indexed", [("png", Value::Str(wide.clone()))]));
        assert_eq!(image_half_size(&store, id), None);
    }

    #[test]
    fn decode_is_bounded_and_expands_every_colour_type_to_rgba() {
        let rgba = decode(&png(UVec2::new(2, 1), png::ColorType::Rgba, |i| vec![10, 20, 30, [255, 128][i]])).unwrap();
        assert_eq!((rgba.size, rgba.rgba, rgba.alpha), (UVec2::new(2, 1), vec![10, 20, 30, 255, 10, 20, 30, 128], AlphaMode::Blend));
        let gray = decode(&png(UVec2::new(2, 1), png::ColorType::Grayscale, |i| vec![[7, 9][i]])).unwrap();
        assert_eq!((gray.rgba, gray.alpha), (vec![7, 7, 7, 255, 9, 9, 9, 255], AlphaMode::Opaque));
        let cutout = decode(&png(UVec2::new(2, 1), png::ColorType::GrayscaleAlpha, |i| vec![50, [0, 255][i]])).unwrap();
        assert_eq!((cutout.rgba, cutout.alpha), (vec![50, 50, 50, 0, 50, 50, 50, 255], AlphaMode::Mask(0.5)));
        let rgb = decode(&png(UVec2::new(3, 2), png::ColorType::Rgb, |i| vec![i as u8, 0, 0])).unwrap();
        assert_eq!(rgb.rgba.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);

        // Bounds: a side, the pixel count, the PNG's length; and a header
        // that lies about the size.
        let blank = |size| png(size, png::ColorType::Grayscale, |_| vec![0]);
        assert!(decode(&blank(UVec2::new(MAX_SIDE + 1, 1))).is_none());
        assert!(header_size(&blank(UVec2::new(MAX_SIDE, 1))).is_some());
        assert!(!within(UVec2::new(MAX_SIDE, MAX_SIDE)));
        assert!(within(UVec2::new(MAX_SIDE, 1953)));
        assert!(!within(UVec2::new(MAX_SIDE, 1954)));
        assert!(header_size(&"A".repeat(MAX_BASE64 + 4)).is_none());
        let mut bytes = base64::engine::general_purpose::STANDARD.decode(blank(UVec2::new(4, 4))).unwrap();
        bytes[19] = 5; // IHDR width 4 → 5, so the CRC no longer matches
        assert!(decode(&base64::engine::general_purpose::STANDARD.encode(bytes)).is_none());
    }

    #[test]
    fn plane_mesh_is_centred_faces_z_and_maps_the_crop() {
        let plane = Plane { size: UVec2::new(200, 100), crop: [0.25, 0.0, 0.75, 0.5] };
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
    fn reconcile_builds_reuses_and_drops_the_image() {
        use super::super::materialize::{Modes, reconcile, setup_mesh_assets, assign_mesh_materials, MeshMaterials};
        use super::super::{CompositionLayers, Drawables, NodeMap};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::ecs::world::CommandQueue;

        let (mut store, id) = store_with_image();
        let photo = png(UVec2::new(4, 2), png::ColorType::Rgba, |i| vec![255, 0, 0, if i == 0 { 0 } else { 200 }]);
        set(&mut store, id, "mesh.geometry", geometry(&photo, [0.0, 0.0, 1.0, 1.0]));

        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<MeshMaterials>();
        world.run_system_once(setup_mesh_assets).unwrap();
        let (mut map, mut layers, mut drawables) = (NodeMap::default(), CompositionLayers::default(), Drawables::default());
        let mut run = |world: &mut World, store: &Store, rebuild: bool| {
            let assets = world.remove_resource::<super::super::MeshAssets>().unwrap();
            let mut queue = CommandQueue::default();
            let mut commands = Commands::new(&mut queue, world);
            let ids = std::collections::BTreeSet::from([id]);
            let rebuild = if rebuild { ids.clone() } else { Default::default() };
            reconcile(store, &ids, &rebuild, &mut map, &mut layers, &mut commands, &assets, &mut drawables, &Modes::default());
            queue.apply(world);
            world.insert_resource(assets);
            world.run_system_once(assign_mesh_materials).unwrap();
            map.entity(id).unwrap()
        };

        let e = run(&mut world, &store, true);
        let plane = world.get::<ImagePlane>(e).unwrap();
        let (image, material) = (plane.image.clone(), plane.material.clone());
        assert_eq!(world.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0, material, "the colour does not replace the image");
        assert!(world.get::<super::super::MeshColor>(e).is_none());
        let m = world.resource::<Assets<StandardMaterial>>().get(&material).unwrap();
        assert!(m.unlit && m.double_sided && m.cull_mode.is_none() && m.alpha_mode == AlphaMode::Blend);
        assert_eq!(m.base_color_texture.as_ref(), Some(&image));
        assert_eq!(world.resource::<Assets<Image>>().get(&image).unwrap().size(), UVec2::new(4, 2));
        let Shape::Box(bounds, centre) = world.get::<Shape>(e).unwrap().clone();
        assert_eq!((bounds.half_size, centre), (Vec3::new(1.0, 0.5, 0.0), Vec3::ZERO));
        let first_mesh = world.get::<Mesh3d>(e).unwrap().0.clone();

        // A crop rebuilds the mesh and box, keeping the texture.
        set(&mut store, id, "mesh.geometry", geometry(&photo, [0.5, 0.0, 1.0, 1.0]));
        let e = run(&mut world, &store, true);
        let plane = world.get::<ImagePlane>(e).unwrap();
        assert_eq!((&plane.image, &plane.material), (&image, &material));
        assert_ne!(world.get::<Mesh3d>(e).unwrap().0, first_mesh);
        let Shape::Box(bounds, _) = world.get::<Shape>(e).unwrap().clone();
        assert_eq!(bounds.half_size, Vec3::new(0.5, 0.5, 0.0));

        // A move keeps everything.
        set(&mut store, id, "transform3d.pos", Value::Vec3([1.0, 2.0, 3.0]));
        let mesh = world.get::<Mesh3d>(e).unwrap().0.clone();
        let e = run(&mut world, &store, false);
        assert_eq!(world.get::<Mesh3d>(e).unwrap().0, mesh);
        assert_eq!(world.get::<ImagePlane>(e).unwrap().image, image);

        // Another PNG decodes again.
        let other = png(UVec2::new(2, 2), png::ColorType::Rgb, |_| vec![0, 0, 255]);
        set(&mut store, id, "mesh.geometry", geometry(&other, [0.0, 0.0, 1.0, 1.0]));
        let e = run(&mut world, &store, true);
        let plane = world.get::<ImagePlane>(e).unwrap();
        assert_ne!(plane.image, image);
        assert_eq!(world.resource::<Assets<StandardMaterial>>().get(&plane.material).unwrap().alpha_mode, AlphaMode::Opaque);

        // An invalid image has no mesh and no box.
        set(&mut store, id, "mesh.geometry", geometry(&other, [0.0, 0.0, 0.0, 1.0]));
        let e = run(&mut world, &store, true);
        assert!(world.get::<Mesh3d>(e).is_none() && world.get::<Shape>(e).is_none() && world.get::<ImagePlane>(e).is_none());

        // Back to a shape: the image goes, and the colour returns.
        set(&mut store, id, "mesh.geometry", geometry(&other, [0.0, 0.0, 1.0, 1.0]));
        run(&mut world, &store, true);
        set(&mut store, id, "mesh.asset", Value::Str("cube".into()));
        let e = run(&mut world, &store, true);
        assert!(world.get::<ImagePlane>(e).is_none());
        assert!(world.get::<super::super::MeshColor>(e).is_some());
        let m = world.resource::<Assets<StandardMaterial>>().get(&world.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0).unwrap();
        assert!(m.base_color_texture.is_none() && !m.unlit);
    }
}
