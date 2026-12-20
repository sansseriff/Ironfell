//! Node → draw data, and node → entity where an entity is due. One function
//! per node type, and a reconcile pass that rewrites what a set of touched
//! nodes derives: every drawable 2D node's [`Doc2d`] in [`Drawables`], and
//! an entity for the nodes Bevy acts on (vision 10 §5): every 3D node, and
//! the 2D nodes in a **Live** subtree ([`Modes`]: the selection's and the
//! hover's). Everything else is drawn, picked and edited from the store and
//! the scene without an entity.

use iron_document::Tree;
use iron_document::composition::{self, Dims};
use super::{CompositionLayers, InComposition, NodeMap, Provenance};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use iron_document::{FacetKind, LeafPath, NodeId, Store, TypeId, Value};
use std::collections::BTreeSet;
use bevy::platform::collections::HashMap;

use crate::bevy_app::scene3d::{ActiveState, Shape};

/// Drawable 2D node: what the document layer emits for it. Geometry is in the
/// node's local space; placement is the store's world affine (vision 10 §3:
/// a 2D entity carries no transform, the scene and the store place it).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Doc2d {
    pub shape: Shape2d,
    pub fill: Option<[f32; 4]>,
    /// Colour, and width, joins, caps and dashes.
    pub stroke: Option<([f32; 4], kurbo::Stroke)>,
    pub shadow: Option<Shadow2d>,
}

/// A drop shadow (the `shadow` component): offset in the parent's space,
/// and the blur's standard deviation (half the authored blur radius).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow2d {
    pub color: [f32; 4],
    pub dx: f32,
    pub dy: f32,
    pub std_dev: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape2d {
    Series(std::sync::Arc<iron_document::retained::Series>),
    /// Spans `(0, 0)` to `(w, h)`: the node origin is the top-left corner.
    /// `radii` round its corners, clockwise from the top-left.
    Rect { w: f32, h: f32, radii: [f32; 4] },
    /// Centred on the node origin, with radii along its x and y; `arc`
    /// (start, sweep, inner) keeps part of it.
    Ellipse { rx: f32, ry: f32, arc: Option<[f32; 3]> },
    /// A scalar-on-a-track control (doc 02 §9.3): a `w`×`h` track with the
    /// knob at fraction `t` along it.
    Slider { w: f32, h: f32, t: f32 },
    /// A path through its contours' points (stage E), in the path's local
    /// space: `outline` is every contour (what is stroked), `fill` the
    /// closed ones (what is filled; none when no contour closes), filled by
    /// the even-odd rule or the non-zero one.
    Path { outline: std::sync::Arc<kurbo::BezPath>, fill: Option<std::sync::Arc<kurbo::BezPath>>, even_odd: bool },
    /// Text (plans/specs/text.md): its box spans `(0, 0)` to `(w, h)`, as a
    /// rect's does, and is what picking and selection use; `glyphs` are
    /// every glyph's outline in the same space, what fill, stroke and
    /// shadow paint. `layout` is kept for the editor's caret.
    /// `paints` are what is drawn (outline glyphs by colour, decorations,
    /// colour glyphs), placed by `offset` like the glyphs.
    Text { w: f32, h: f32, glyphs: std::sync::Arc<kurbo::BezPath>, paints: std::sync::Arc<Vec<iron_text::TextPaint>>, layout: std::sync::Arc<iron_text::TextLayout>, offset: [f32; 2] },
    /// A table (plans/specs/layout-and-tables.md §3): its box spans `(0, 0)`
    /// to `(w, h)`; `decor` is what it draws under its cells, its bands and
    /// lines (`iron_document::table::decor`).
    Table { w: f32, h: f32, decor: std::sync::Arc<iron_document::table::Decor> },
}

/// Every drawable 2D node's draw data, by node, whether or not the node has
/// an entity. The reconciler keeps it current; the draw walk, picking, the
/// selection overlay and the tools read it.
#[derive(Resource, Default)]
pub struct Drawables(pub HashMap<NodeId, Doc2d>);

/// Which 2D subtrees are **Live** (vision 10 §5.2): their nodes have
/// entities, so a Bevy-side system can act on them. Chosen by policy each
/// frame (`decide_modes`): the selection and the hover, with their ancestors
/// inside the composition and their descendants. Retained subtrees, which is
/// everything else, have no entities.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct Modes {
    pub live: BTreeSet<NodeId>,
    /// The 3D compositions shown (`EN-11`): only their nodes have entities.
    /// `None` while the store observes everything (every 3D composition).
    pub shown_3d: Option<BTreeSet<NodeId>>,
}

impl Modes {
    /// Whether a node is due an entity: a 3D node when its composition is
    /// shown, a 2D node when Live.
    pub fn wants_entity(&self, store: &Store, id: NodeId) -> bool {
        self.live.contains(&id) || (in_3d(store, id) && self.shown_3d.as_ref().is_none_or(|s| composition::composition_of(store.tree(), id).is_some_and(|c| s.contains(&c))))
    }
}

/// The most descendants a picked node brings into the Live set. Past this
/// a hovered 100k-shape group would spawn an entity per shape (3.9 s at 100k
/// on the container); its own node, ancestors and direct children suffice
/// until a producer asks for more (vision 10 §8 Q2).
const LIVE_BUDGET: usize = 2_000;

/// The Live set from the selection and hover: each picked node's ancestors
/// up to its composition and its subtree, the latter within [`LIVE_BUDGET`].
pub(super) fn decide_modes(store: Res<super::DocumentStore>, sel: Res<crate::SelectionState>, mut modes: ResMut<Modes>) {
    let doc = store.0.tree();
    let mut live = BTreeSet::new();
    for &id in sel.selected.iter().chain(sel.hovered.iter()) {
        if doc.live(id).is_none() {
            continue;
        }
        for n in super::nest::lineage(doc, id) {
            live.insert(n);
        }
        // Counted only up to the budget: this runs every frame, and a
        // hovered group of a large import has tens of thousands below it.
        match doc.descendants_within(id, LIVE_BUDGET) {
            Some(below) => live.extend(below),
            None => live.extend(doc.children(id).iter().copied()),
        }
    }
    if modes.live != live {
        modes.live = live;
    }
    // Shown directly, or through an embed on a shown page.
    let shown_3d = store.0.shown_compositions().map(|cs| cs.into_iter().flat_map(|c| store.0.pages_shown_from(c)).filter(|&c| composition::dims(doc, c) == Some(Dims::Three)).collect::<BTreeSet<_>>());
    if modes.shown_3d != shown_3d {
        modes.shown_3d = shown_3d;
    }
}

/// Spawn and despawn 2D entities as subtrees enter and leave the Live set.
/// Draw data is already in [`Drawables`]; only the entity comes and goes.
pub(super) fn sync_live(
    store: Res<super::DocumentStore>,
    modes: Res<Modes>,
    mut map: ResMut<NodeMap>,
    mut layers: ResMut<CompositionLayers>,
    mut drawables: ResMut<Drawables>,
    mut commands: Commands,
    assets: Option<Res<MeshAssets>>,
) {
    if !modes.is_changed() {
        return;
    }
    let Some(assets) = assets else { return };
    let doc = store.0.tree();
    let gone: Vec<NodeId> = map.ids().filter(|&id| !modes.wants_entity(&store.0, id)).collect();
    for id in gone {
        if let Some(e) = map.remove(id)
            && let Ok(mut ec) = commands.get_entity(e)
        {
            ec.try_despawn();
        }
    }
    // A 3D composition shown again brings its nodes' entities back.
    let shown: Vec<NodeId> = match &modes.shown_3d {
        Some(s) => s.iter().flat_map(|&c| doc.descendants(c)).collect(),
        None => Vec::new(),
    };
    for &id in modes.live.iter().chain(&shown) {
        if map.entity(id).is_some() || doc.live(id).is_none() || !drawable(doc, id) {
            continue;
        }
        if let Some(e) = spawn(&store.0, id, &mut layers, &mut commands, &assets, &mut drawables) {
            map.insert(id, e);
        }
    }
}

use iron_document::geom::PATH_HIT;

impl Shape2d {
    pub fn contains_local(&self, p: Vec2) -> bool {
        match self {
            &Shape2d::Rect { w, h, radii } if radii.iter().any(|&r| r > 0.0) => {
                use kurbo::Shape;
                super::nest::rounded_rect(w, h, radii).contains(kurbo::Point::new(p.x as f64, p.y as f64))
            }
            &Shape2d::Slider { w, h, t } => iron_document::slider::contains(w as f64, h as f64, t as f64, kurbo::Point::new(p.x as f64, p.y as f64)),
            &Shape2d::Rect { w, h, .. } | &Shape2d::Text { w, h, .. } | &Shape2d::Table { w, h, .. } => p.x >= 0.0 && p.y >= 0.0 && p.x <= w && p.y <= h,
            &Shape2d::Ellipse { rx, ry, arc: None } => (p / Vec2::new(rx, ry).max(Vec2::splat(1e-6))).length_squared() <= 1.0,
            Shape2d::Ellipse { .. } => {
                use kurbo::Shape;
                super::nest::shape_path(self).winding(kurbo::Point::new(p.x as f64, p.y as f64)) != 0
            }
            Shape2d::Series(s) => s.pick(kurbo::Point::new(p.x as f64, p.y as f64), PATH_HIT).is_some(),
            Shape2d::Path { outline, fill, even_odd } => {
                use kurbo::{ParamCurveNearest, Shape};
                let q = kurbo::Point::new(p.x as f64, p.y as f64);
                if let Some(fill) = fill {
                    let w = fill.winding(q);
                    if if *even_odd { w % 2 != 0 } else { w != 0 } {
                        return true;
                    }
                }
                outline.segments().any(|s| s.nearest(q, 0.01).distance_sq <= PATH_HIT * PATH_HIT)
            }
        }
    }
}

/// A path node's outline: every contour, in the path's space
/// (`iron_document::contour`).
pub fn path_outline(store: &Store, id: NodeId) -> std::sync::Arc<kurbo::BezPath> {
    iron_document::contour::geometry(store, id).outline().clone()
}

/// A `stroke` component's style as kurbo strokes: Iron's names are SVG's.
pub fn stroke_style(store: &Store, id: NodeId) -> kurbo::Stroke {
    let r = Reader { store, id };
    let word = |leaf: &str, default: &str| r.str(leaf).unwrap_or_else(|| default.to_owned());
    let join = match word("stroke.join", "round").as_str() {
        "miter" => kurbo::Join::Miter,
        "bevel" => kurbo::Join::Bevel,
        _ => kurbo::Join::Round,
    };
    let cap = match word("stroke.cap", "round").as_str() {
        "butt" => kurbo::Cap::Butt,
        "square" => kurbo::Cap::Square,
        _ => kurbo::Cap::Round,
    };
    let dash: Vec<f64> = word("stroke.dash", "").split(|c: char| c == ',' || c.is_whitespace()).filter_map(|v| v.parse().ok()).collect();
    let solid = dash.is_empty() || dash.iter().any(|&d| d < 0.0 || !d.is_finite()) || dash.iter().all(|&d| d == 0.0);
    let style = kurbo::Stroke::new(r.num("stroke.width", 1.0) as f64).with_join(join).with_caps(cap).with_miter_limit(r.num("stroke.miter", 4.0) as f64);
    if solid {
        return style;
    }
    // SVG's `pathLength` (plans/specs/plot.md §2): dashes measured against
    // a nominal length, scaled to the path's own.
    let nominal = r.num("stroke.path_length", 0.0) as f64;
    let scale = if nominal > 0.0 && store.tree().live(id).is_some_and(|n| n.ty.name() == "path") {
        use kurbo::ParamCurveArclen as _;
        let length: f64 = path_outline(store, id).segments().map(|s| s.arclen(1e-3)).sum();
        if length > 0.0 { length / nominal } else { 1.0 }
    } else {
        1.0
    };
    let dash: Vec<f64> = dash.into_iter().map(|d| d * scale).collect();
    style.with_dashes(r.num("stroke.dash_offset", 0.0) as f64 * scale, dash)
}

/// Half the side of an `empty`'s marker box, in document units.
pub const EMPTY_HALF: f64 = 6.0;

/// Marker for materialised 3D nodes.
#[derive(Component, Debug, Clone, Copy)]
pub struct Doc3d;

/// Shared handles for `mesh` nodes. Meshes are looked up by the node's
/// `mesh.asset` string: `torus` (the default), and the unit `cube`,
/// `cylinder` (radius 0.5, height 1 along Y) and `sphere` (radius 0.5),
/// sized through `transform3d.scale`.
#[derive(Resource)]
pub struct MeshAssets {
    pub torus: Handle<Mesh>,
    pub torus_bounds: Cuboid,
    pub cube: Handle<Mesh>,
    pub cylinder: Handle<Mesh>,
    pub sphere: Handle<Mesh>,
    /// The checker material a mesh without a `fill` shows.
    pub material: Handle<StandardMaterial>,
    /// What the gas producer's particles are drawn with (`gas.rs`).
    pub gas_material: Handle<StandardMaterial>,
}

/// Bounds for an indexed mesh's `mesh.geometry` buffers; mirrored by
/// `INDEXED_MESH_LIMITS` in `src-ui/model/scene.ts` for early worker errors.
pub(crate) const MIN_INDEXED_POSITIONS: usize = 9;
pub(crate) const MAX_INDEXED_POSITIONS: usize = 3_000_000;
pub(crate) const MIN_INDEXED_INDICES: usize = 3;
pub(crate) const MAX_INDEXED_INDICES: usize = 6_000_000;

/// Known `mesh.asset` kinds; unknown names fall back to `Torus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MeshAsset {
    Torus,
    Cube,
    Cylinder,
    Sphere,
    Indexed,
    Image,
}

impl MeshAsset {
    pub(crate) const INDEXED_NAME: &'static str = "indexed";

    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            "cube" => Self::Cube,
            "cylinder" => Self::Cylinder,
            "sphere" => Self::Sphere,
            Self::INDEXED_NAME => Self::Indexed,
            "image" => Self::Image,
            _ => Self::Torus,
        }
    }
}

/// Why an indexed mesh's `mesh.geometry` failed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IndexedGeometryError {
    Missing,
    NotRecord,
    BadBuffer(&'static str),
    BadLength { field: &'static str, len: usize },
    NonFinite(&'static str),
    InvalidIndex,
    IndexOutOfRange { index: usize, vertices: usize },
    ColorOutOfRange,
}

impl std::fmt::Display for IndexedGeometryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("missing mesh.geometry"),
            Self::NotRecord => f.write_str("mesh.geometry must be a record"),
            Self::BadBuffer(field) => write!(f, "geometry.{field} must be a numeric series"),
            Self::BadLength { field, len } => write!(f, "invalid geometry.{field} length ({len})"),
            Self::NonFinite(field) => write!(f, "geometry.{field} contains non-finite f32 values"),
            Self::InvalidIndex => f.write_str("geometry.indices must contain non-negative integer vertex indices"),
            Self::IndexOutOfRange { index, vertices } => write!(f, "geometry.indices vertex index {index} out of range (vertices: {vertices})"),
            Self::ColorOutOfRange => f.write_str("geometry.colors values must be in [0, 1]"),
        }
    }
}

pub(crate) struct IndexedGeometry {
    positions: std::sync::Arc<[f64]>,
    indices: std::sync::Arc<[f64]>,
    normals: Option<std::sync::Arc<[f64]>>,
    colors: Option<std::sync::Arc<[f64]>>,
    pub(crate) bounds: Cuboid,
    pub(crate) center: Vec3,
}

impl IndexedGeometry {
    pub(crate) fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let positions = &*self.positions;
        let vertex = move |index: f64| {
            let base = index as usize * 3;
            Vec3::new(positions[base] as f32, positions[base + 1] as f32, positions[base + 2] as f32)
        };
        self.indices.chunks_exact(3).map(move |tri| [vertex(tri[0]), vertex(tri[1]), vertex(tri[2])])
    }
}

pub(crate) fn validate_indexed_geometry(store: &Store, id: NodeId) -> Result<IndexedGeometry, IndexedGeometryError> {
    let geometry = store.resolved(id, "mesh.geometry".parse().unwrap()).ok_or(IndexedGeometryError::Missing)?;
    parse_indexed_geometry(&geometry)
}

fn parse_indexed_geometry(geometry: &Value) -> Result<IndexedGeometry, IndexedGeometryError> {
    if !matches!(geometry, Value::Record { .. }) {
        return Err(IndexedGeometryError::NotRecord);
    }
    let required = |name: &'static str| -> Result<std::sync::Arc<[f64]>, IndexedGeometryError> {
        geometry
            .field(name)
            .and_then(|field| field.as_series().map(|(data, _)| std::sync::Arc::clone(data)))
            .ok_or(IndexedGeometryError::BadBuffer(name))
    };
    let optional = |name: &'static str| -> Result<Option<std::sync::Arc<[f64]>>, IndexedGeometryError> {
        match geometry.field(name) {
            None => Ok(None),
            Some(field) => field
                .as_series()
                .map(|(data, _)| Some(std::sync::Arc::clone(data)))
                .ok_or(IndexedGeometryError::BadBuffer(name)),
        }
    };
    let positions = required("positions")?;
    if !(MIN_INDEXED_POSITIONS..=MAX_INDEXED_POSITIONS).contains(&positions.len()) || positions.len() % 3 != 0 {
        return Err(IndexedGeometryError::BadLength { field: "positions", len: positions.len() });
    }
    let indices = required("indices")?;
    if !(MIN_INDEXED_INDICES..=MAX_INDEXED_INDICES).contains(&indices.len()) || indices.len() % 3 != 0 {
        return Err(IndexedGeometryError::BadLength { field: "indices", len: indices.len() });
    }
    let count = positions.len() / 3;
    for &index in indices.iter() {
        if !index.is_finite() || index.fract() != 0.0 || index < 0.0 {
            return Err(IndexedGeometryError::InvalidIndex);
        }
        if index >= count as f64 {
            return Err(IndexedGeometryError::IndexOutOfRange { index: index as usize, vertices: count });
        }
    }
    for point in positions.chunks_exact(3) {
        let vertex = Vec3::new(point[0] as f32, point[1] as f32, point[2] as f32);
        if !vertex.is_finite() {
            return Err(IndexedGeometryError::NonFinite("positions"));
        }
    }
    // Derive exact local bounds from referenced triangle vertices so unreferenced
    // vertices cannot inflate bounds beyond the rendered/hittable geometry.
    let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
    for &index in indices.iter() {
        let base = index as usize * 3;
        let vertex = Vec3::new(positions[base] as f32, positions[base + 1] as f32, positions[base + 2] as f32);
        min = min.min(vertex);
        max = max.max(vertex);
    }
    let normals = optional("normals")?;
    if let Some(data) = &normals {
        if data.len() != positions.len() {
            return Err(IndexedGeometryError::BadLength { field: "normals", len: data.len() });
        }
        if !data.iter().all(|value| (*value as f32).is_finite()) {
            return Err(IndexedGeometryError::NonFinite("normals"));
        }
    }
    let colors = optional("colors")?;
    if let Some(data) = &colors {
        if data.len() != count * 4 {
            return Err(IndexedGeometryError::BadLength { field: "colors", len: data.len() });
        }
        if !data.iter().all(|value| (0.0..=1.0).contains(value)) {
            return Err(IndexedGeometryError::ColorOutOfRange);
        }
    }
    let half_min = min * 0.5;
    let half_max = max * 0.5;
    Ok(IndexedGeometry {
        positions,
        indices,
        normals,
        colors,
        bounds: Cuboid { half_size: half_max - half_min },
        center: half_max + half_min,
    })
}

pub(crate) fn indexed_mesh(store: &Store, id: NodeId) -> Result<(Mesh, Cuboid, Vec3), IndexedGeometryError> {
    let geometry = validate_indexed_geometry(store, id)?;
    let vectors = |data: &[f64]| -> Vec<[f32; 3]> {
        data.chunks_exact(3).map(|point| [point[0] as f32, point[1] as f32, point[2] as f32]).collect()
    };
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vectors(&geometry.positions));
    mesh.insert_indices(bevy::mesh::Indices::U32(geometry.indices.iter().map(|&index| index as u32).collect()));
    if let Some(normals) = geometry.normals.as_deref() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vectors(normals));
    } else {
        mesh.compute_area_weighted_normals();
    }
    if let Some(colors) = geometry.colors.as_deref() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors.chunks_exact(4).map(|color| [color[0] as f32, color[1] as f32, color[2] as f32, color[3] as f32]).collect::<Vec<_>>());
    }
    Ok((mesh, geometry.bounds, geometry.center))
}

impl MeshAssets {
    /// The mesh for an asset name; `None` for an unknown one.
    pub fn mesh(&self, asset: &str) -> Option<Handle<Mesh>> {
        Some(match asset {
            "torus" => self.torus.clone(),
            "cube" => self.cube.clone(),
            "cylinder" => self.cylinder.clone(),
            "sphere" => self.sphere.clone(),
            _ => return None,
        })
    }

    /// The asset's extent before the node's scale (`scene3d::update_aabbes`
    /// applies it).
    pub fn bounds(&self, asset: &str) -> Cuboid {
        match MeshAsset::from_name(asset) {
            MeshAsset::Cube | MeshAsset::Cylinder | MeshAsset::Sphere => Cuboid::from_size(Vec3::ONE),
            _ => self.torus_bounds,
        }
    }
}

/// A mesh node's `fill.color`, resolved, how its surface looks, and its
/// roughness and metallic in thousandths (`Look::finish`);
/// `assign_mesh_materials` turns them into a material.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MeshColor(pub [f32; 4], pub Look, pub [u16; 2]);

/// A surface (`mesh.look`, bitter-lesson BL-6): matte; glass, smooth and
/// see-through; or unlit, a `line3`'s flat colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    Matte,
    Glass,
    Unlit,
}

impl Look {
    /// `mesh.roughness` and `mesh.metallic` clamped to 0..1, the look's own
    /// where not finite (unlit has none), in thousandths so near-equal finishes share a
    /// material.
    pub fn finish(self, roughness: Option<f64>, metallic: Option<f64>) -> [u16; 2] {
        if self == Look::Unlit {
            return [0, 0];
        }
        let own = if self == Look::Glass { 0.06 } else { 0.7 };
        let unit = |x: Option<f64>, own: f64| (x.filter(|x| x.is_finite()).unwrap_or(own).clamp(0.0, 1.0) * 1000.0).round() as u16;
        [unit(roughness, own), unit(metallic, 0.0)]
    }
}

/// A `line3`'s points, its own space; `build_line_meshes` makes its mesh.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct LinePoints(pub Vec<[f32; 3]>);

/// One `StandardMaterial` per distinct colour, look and finish, forgotten
/// all at once past `MESH_MATERIALS_MAX`: meshes hold their own handles, so
/// that only ends sharing with later ones, and a sweep of colours or
/// roughness cannot grow it without bound.
#[derive(Resource, Default)]
pub struct MeshMaterials(HashMap<([u32; 4], Look, [u16; 2]), Handle<StandardMaterial>>);
const MESH_MATERIALS_MAX: usize = 1024;

/// A `line3`'s mesh from its points: a line list, one segment between each
/// two finite neighbours, so a NaN point breaks it. Also updates `CurrentVolume`
/// so 3D cameras frame polylines alongside meshes (`BL-18`).
pub(super) fn build_line_meshes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    lines: Query<(Entity, &LinePoints, &Transform), Or<(Changed<LinePoints>, Changed<Transform>)>>,
) {
    for (e, LinePoints(points), transform) in &lines {
        let ok = |p: &[f32; 3]| p.iter().all(|x| x.is_finite());
        let segments: Vec<[f32; 3]> = points.windows(2).filter(|w| ok(&w[0]) && ok(&w[1])).flat_map(|w| [w[0], w[1]]).collect();
        let bounds = segments.iter().map(|&p| transform.transform_point(Vec3::from_array(p))).fold(None::<(Vec3, Vec3)>, |acc, p| Some(match acc { Some((a, b)) => (a.min(p), b.max(p)), None => (p, p) }));
        // The browser probe captures lines after their first extraction.
        let usage = if cfg!(feature = "coax-probe") { RenderAssetUsages::default() } else { RenderAssetUsages::RENDER_WORLD };
        let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::LineList, usage);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, segments);
        let mut ec = commands.entity(e);
        ec.insert(Mesh3d(meshes.add(mesh)));
        match bounds {
            Some((lo, hi)) => { ec.insert(crate::bevy_app::scene3d::CurrentVolume(bevy::shape::Aabb3d { min: lo.into(), max: hi.into() })); }
            None => { ec.remove::<crate::bevy_app::scene3d::CurrentVolume>(); }
        }
    }
}

fn mesh_local_cuboid(mesh: &Mesh) -> Cuboid {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    if let Ok(triangles) = mesh.triangles() {
        for tri in triangles {
            for v in tri.vertices {
                min = min.min(v);
                max = max.max(v);
            }
        }
    }
    if min.is_finite() && max.is_finite() {
        Cuboid { half_size: max * 0.5 - min * 0.5 }
    } else {
        Cuboid::from_size(Vec3::ONE)
    }
}

pub(crate) fn setup_mesh_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(uv_debug_texture())),
        ..default()
    });
    let gas_material = materials.add(StandardMaterial { base_color: Color::srgb(0.98, 0.6, 0.15), perceptual_roughness: 0.6, ..default() });
    let torus_mesh = Torus::default().mesh().major_resolution(8).minor_resolution(6).build();
    let torus_bounds = mesh_local_cuboid(&torus_mesh);
    let torus = meshes.add(torus_mesh);
    let cube = meshes.add(Cuboid::from_size(Vec3::ONE).mesh());
    let cylinder = meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(24));
    let sphere = meshes.add(Sphere::new(0.5).mesh().ico(1).expect("icosphere"));
    commands.insert_resource(MeshAssets {
        torus,
        torus_bounds,
        cube,
        cylinder,
        sphere,
        material,
        gas_material,
    });
}

/// Give every mesh whose colour changed a material of that colour, look and
/// finish; a translucent colour blends. Materials are shared (`MeshMaterials`).
pub(super) fn assign_mesh_materials(
    mut cache: ResMut<MeshMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Option<Res<MeshAssets>>,
    mut removed: RemovedComponents<MeshColor>,
    mut query: Query<(&mut MeshMaterial3d<StandardMaterial>, Option<&MeshColor>), Changed<MeshColor>>,
    mut uncoloured: Query<&mut MeshMaterial3d<StandardMaterial>, (Without<MeshColor>, Without<super::image_plane::ImagePlane>)>,
) {
    let Some(assets) = assets else { return };
    for e in removed.read() {
        if let Ok(mut material) = uncoloured.get_mut(e)
            && material.0 != assets.material
        {
            material.0 = assets.material.clone();
        }
    }
    for (mut material, color) in &mut query {
        let handle = match color {
            None => assets.material.clone(),
            Some(MeshColor(c, look, finish)) => {
                let key = (c.map(f32::to_bits), *look, *finish);
                if cache.0.len() >= MESH_MATERIALS_MAX && !cache.0.contains_key(&key) {
                    cache.0.clear();
                }
                let [roughness, metallic] = finish.map(|x| x as f32 / 1000.0);
                cache
                    .0
                    .entry(key)
                    .or_insert_with(|| {
                        materials.add(match look {
                            Look::Matte => StandardMaterial {
                                base_color: Color::srgba(c[0], c[1], c[2], c[3]),
                                alpha_mode: if c[3] < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque },
                                perceptual_roughness: roughness,
                                metallic,
                                ..default()
                            },
                            // Glass: mostly clear whatever the colour says (an opaque
                            // colour is its tint), smooth, both faces lit.
                            Look::Glass => StandardMaterial {
                                base_color: Color::srgba(c[0], c[1], c[2], if c[3] < 1.0 { c[3] } else { 0.28 }),
                                alpha_mode: AlphaMode::Blend,
                                perceptual_roughness: roughness,
                                metallic,
                                reflectance: 0.9,
                                double_sided: true,
                                cull_mode: None,
                                ..default()
                            },
                            Look::Unlit => StandardMaterial {
                                base_color: Color::srgba(c[0], c[1], c[2], c[3]),
                                alpha_mode: if c[3] < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque },
                                unlit: true,
                                ..default()
                            },
                        })
                    })
                    .clone()
            }
        };
        if material.0 != handle {
            material.0 = handle;
        }
    }
}

/// Mesh nodes whose geometry or image leaves moved in `changes`: a
/// value (a binding, a preview), a slot (a `Set`, a facet added or removed,
/// undo and redo, which apply ops) or a mark. Only their meshes are rebuilt;
/// a created or loaded node spawns, and a spawn always builds.
pub(super) fn mesh_rebuilds(changes: &iron_document::Changes) -> BTreeSet<NodeId> {
    let leaves: [LeafPath; 9] = [
        "mesh.asset",
        "mesh.geometry",
        "mesh.image",
        "mesh.image_width",
        "mesh.image_height",
        "mesh.crop_left",
        "mesh.crop_top",
        "mesh.crop_right",
        "mesh.crop_bottom",
    ]
    .map(|l| l.parse().expect("declared leaf"));
    changes.values.iter().chain(&changes.slots).chain(&changes.marks).filter(|l| leaves.contains(&l.path)).map(|l| l.node).collect()
}

/// Bring `affected` nodes' entities and draw data up to date; `rebuild`
/// names the mesh nodes whose mesh must be built again (`mesh_rebuilds`),
/// so a move or a recolour keeps an indexed mesh's handle.
pub(super) fn reconcile(
    store: &Store,
    affected: &BTreeSet<NodeId>,
    rebuild: &BTreeSet<NodeId>,
    map: &mut NodeMap,
    layers: &mut CompositionLayers,
    commands: &mut Commands,
    assets: &MeshAssets,
    drawables: &mut Drawables,
    modes: &Modes,
) {
    let doc = store.tree();
    let _ = FacetKind::ALL; // keep the import meaningful for readers
    // A contour or a point has no entity of its own: its path is redrawn
    // instead. Tombstoned nodes still name their parent, so a deleted point
    // finds its path.
    let parts = ["point", "contour"].map(|t| TypeId::lookup(t).expect("registered"));
    let path_ty = TypeId::lookup("path").expect("registered");
    let mut with_paths = affected.clone();
    for &id in affected {
        let mut cur = doc.node(id).filter(|n| parts.contains(&n.ty)).and_then(|n| n.parent);
        while let Some(p) = cur.and_then(|p| doc.node(p)) {
            if p.ty == path_ty {
                with_paths.insert(p.id);
                break;
            }
            cur = p.parent;
        }
    }
    let affected = &with_paths;

    // Pass 1: draw data for every touched node, and an entity where one is due.
    for &id in affected {
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        if crate::vector::probe::lifecycle::patch(id, || {
            assert!(!rebuild.contains(&id));
            let r = Reader { store, id };
            (r.global_3d().to_matrix(), r.color("fill.color").unwrap())
        }) { continue; }
        match (doc.live(id), map.entity(id)) {
            (Some(_), None) => {
                if !drawable(doc, id) {
                    continue;
                }
                if modes.wants_entity(store, id) {
                    if let Some(e) = spawn(store, id, layers, commands, assets, drawables) {
                        map.insert(id, e);
                    }
                } else {
                    write_values(store, id, layers, None, assets, drawables, false);
                }
            }
            (None, Some(_)) => {
                let e = map.remove(id).expect("checked");
                drawables.0.remove(&id);
                if let Ok(mut ec) = commands.get_entity(e) {
                    ec.try_despawn();
                }
            }
            (Some(_), Some(e)) => {
                if let Ok(mut ec) = commands.get_entity(e) {
                    write_values(store, id, layers, Some(&mut ec), assets, drawables, rebuild.contains(&id));
                }
            }
            (None, None) => {
                drawables.0.remove(&id);
            }
        }
    }

    // Pass 2: 3D placement below a moved 3D node. Entities are flat (no
    // `ChildOf`, so Bevy propagates nothing for document nodes); the store
    // computes every world affine, and a 3D ancestor's move is written to
    // each materialised descendant here, as the whole pose (`pose_3d`): the
    // `Transform` too, which `CurrentVolume` and the gizmo follow. 3D nodes
    // are few; 2D entities carry no transform at all.
    for &id in affected {
        if doc.live(id).is_none() || !in_3d(store, id) {
            continue;
        }
        for d in doc.descendants(id) {
            if affected.contains(&d) {
                continue;
            }
            #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
            if crate::vector::probe::lifecycle::patch(d, || {
                let r = Reader { store, id: d };
                (r.global_3d().to_matrix(), r.color("fill.color").unwrap())
            }) { continue; }
            let Some(e) = map.entity(d) else { continue };
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.insert(Reader { store, id: d }.pose_3d());
            }
        }
    }
}

/// Nothing in a `library` is materialised but definitions' templates' 2D
/// content: references draw it in place (instance-cache.md phase D), and
/// it shows nowhere else, since no composition holds it. A repeat's
/// template is not drawn either; its copies are (plans/specs/repeat.md).
fn drawable(doc: Tree<'_>, id: NodeId) -> bool {
    if iron_document::expand::in_repeat_template(doc, id) {
        return false;
    }
    let library = TypeId::lookup("library").expect("registered");
    let template = TypeId::lookup("template").expect("registered");
    let mut in_template = false;
    let mut cur = Some(id);
    while let Some(n) = cur.and_then(|c| doc.live(c)) {
        if n.ty == template && n.id != id {
            in_template = true;
        }
        if n.ty == library {
            return in_template;
        }
        cur = n.parent;
    }
    true
}

/// Spawn the entity for a live node, or `None` for node types that have no
/// runtime form (clip, timeline, entity, the library types).
fn spawn(store: &Store, id: NodeId, layers: &mut CompositionLayers, commands: &mut Commands, assets: &MeshAssets, drawables: &mut Drawables) -> Option<Entity> {
    let node = store.tree().live(id)?;
    let mut ec = match node.ty.name() {
        // An embed is placed like a group; what it shows is drawn through it
        // (`nest`), never parented to it.
        // An embed inside a 3D composition is a plane in it (ECM §7.4): 3D
        // content the composition's cameras see; `planes` gives it its mesh
        // and texture.
        "embed" if in_3d(store, id) => commands.spawn((Provenance(id), Doc3d, ActiveState::default(), Name::new(format!("embed plane {id}")), Visibility::default())),
        "group" | "use" | "embed" => commands.spawn((Provenance(id), Name::new(format!("{} {id}", node.ty)), Visibility::default())),
        "rect" | "ellipse" | "slider" | "path" | "text" | "empty" | "table" | "raster" => {
            commands.spawn((Provenance(id), Name::new(format!("{} {id}", node.ty)), Visibility::default()))
        }
        // A camera node is a pose: embeds that name it look through it.
        "camera" => commands.spawn((Provenance(id), Name::new(format!("camera {id}")), Visibility::default())),
        // Its mesh is built from its points (`build_line_meshes`).
        "line3" => commands.spawn((Provenance(id), Doc3d, Name::new(format!("line3 {id}")), MeshMaterial3d(assets.material.clone()), ActiveState::default())),
        "mesh" => {
            commands.spawn((
                Provenance(id),
                Doc3d,
                Name::new(format!("mesh {id}")),
                MeshMaterial3d(assets.material.clone()),
                ActiveState::default(),
            ))
        }
        _ => return None,
    };
    write_values(store, id, layers, Some(&mut ec), assets, drawables, true);
    Some(ec.id())
}

/// Rewrite every derived component from the node's current *resolved* values:
/// a bound slot contributes what its binding evaluates to, a previewed slot
/// what the gesture says. Authored constants are read the same way. A mesh's
/// mesh is built only with `build_mesh` (`mesh_rebuilds`); its pose is
/// always written, which also wakes the embeds that show it.
fn write_values(store: &Store, id: NodeId, layers: &mut CompositionLayers, mut ec: Option<&mut EntityCommands>, assets: &MeshAssets, drawables: &mut Drawables, build_mesh: bool) {
    let Some(node) = store.tree().live(id) else { return };
    let r = Reader { store, id };
    // Which panel draws it: 2D panels filter on this; 3D content goes on its
    // composition's render layer, which only that composition's cameras see.
    let composition = iron_document::composition::composition_of(store.tree(), id);
    if let Some(ec) = ec.as_deref_mut() {
        ec.insert(InComposition(composition));
    }
    // 3D nodes always have an entity; 2D ones may not.
    let Some(ec3) = ec.as_deref_mut() else {
        if let "rect" | "ellipse" | "slider" | "path" | "text" | "table" | "raster" = node.ty.name() {
            drawables.0.insert(id, r.doc2d(node.ty.name()));
        }
        return;
    };
    let ec = ec3;
    // A 3D entity's pose is Iron's world affine, written as both the
    // `Transform` and the `GlobalTransform`: flat entities have nothing to
    // propagate, so Bevy's sync only ever copies the same value, and the
    // `Transform` keeps `scene3d::update_aabbes` and the gizmo current.
    match node.ty.name() {
        "embed" if in_3d(store, id) => {
            ec.insert((r.pose_3d(), RenderLayers::layer(layers.of(composition))));
        }
        "group" | "use" | "embed" => {}
        "rect" | "ellipse" | "slider" | "path" | "text" | "empty" | "table" | "raster" => {
            let d = r.doc2d(node.ty.name());
            drawables.0.insert(id, d.clone());
            ec.insert(d);
        }
        "camera" => {
            ec.insert(r.pose_3d());
        }
        "line3" => {
            let points: Vec<[f32; 3]> = match store.resolved(id, "line3.points".parse().expect("declared leaf")) {
                Some(iron_document::Value::Series { data, .. }) => data.chunks_exact(3).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect(),
                _ => Vec::new(),
            };
            let color = r.color("fill.color").unwrap_or([0.2, 0.2, 0.2, 1.0]);
            ec.insert((r.pose_3d(), LinePoints(points), MeshColor(color, Look::Unlit, [0, 0]), RenderLayers::layer(layers.of(composition))));
        }
        "mesh" => {
            ec.insert(r.pose_3d());
            let asset = r.str("mesh.asset").unwrap_or_else(|| "torus".to_owned());
            let kind = MeshAsset::from_name(&asset);
            ec.insert(RenderLayers::layer(layers.of(composition)));
            if build_mesh && kind != MeshAsset::Image {
                super::image_plane::clear(ec, &assets.material);
            }
            if !build_mesh {
                // A move or a recolour keeps the mesh, and its handle.
            } else {
                match kind {
                    MeshAsset::Image => super::image_plane::build(store, id, ec),
                    MeshAsset::Indexed => match indexed_mesh(store, id) {
                        Ok((mesh, bounds, center)) => {
                            ec.insert(Shape::Box(bounds, center));
                            ec.queue(move |mut entity: EntityWorldMut| {
                                entity.resource_scope(|entity, mut meshes: Mut<Assets<Mesh>>| {
                                    entity.insert(Mesh3d(meshes.add(mesh)));
                                });
                            });
                        }
                        Err(err) => {
                            warn!(target: "iron::mesh", "mesh {id}: {err}");
                            ec.remove::<(Mesh3d, Shape, crate::bevy_app::scene3d::CurrentVolume)>();
                        }
                    },
                    MeshAsset::Torus | MeshAsset::Cube | MeshAsset::Cylinder | MeshAsset::Sphere => {
                        let mesh = assets.mesh(&asset).unwrap_or_else(|| assets.torus.clone());
                        ec.insert((Mesh3d(mesh), Shape::Box(assets.bounds(&asset), Vec3::ZERO)));
                    }
                }
            }
            let look = match r.str("mesh.look").as_deref() {
                Some("glass") => Look::Glass, Some("unlit") => Look::Unlit, _ => Look::Matte,
            };
            // An image shows its texture, whatever the fill says.
            match r.color("fill.color").filter(|_| kind != MeshAsset::Image) {
                Some(c) => {
                    let number = |leaf| r.get(leaf).and_then(|v| v.as_f64());
                    ec.insert(MeshColor(c, look, look.finish(number("mesh.roughness"), number("mesh.metallic"))));
                }
                None => {
                    ec.remove::<MeshColor>();
                }
            }
        }
        _ => {}
    }
}

impl Reader<'_> {
    /// A drawable 2D node's draw data from its resolved values.
    fn doc2d(&self, ty: &str) -> Doc2d {
        let (store, id, r) = (self.store, self.id, self);
        {
            // An empty is a box with a cross for picking, drawn by nothing
            // here: the select tool's overlay shows the marker near the
            // pointer, in scope (component-model.md §4.2).
            if ty == "empty" {
                let h = EMPTY_HALF;
                let mut marker = kurbo::BezPath::new();
                marker.move_to((-h, -h));
                marker.line_to((h, -h));
                marker.line_to((h, h));
                marker.line_to((-h, h));
                marker.close_path();
                marker.move_to((-h, 0.0));
                marker.line_to((h, 0.0));
                marker.move_to((0.0, -h));
                marker.line_to((0.0, h));
                let shape = Shape2d::Path { outline: std::sync::Arc::new(marker), fill: None, even_odd: false };
                return Doc2d { shape, fill: None, stroke: None, shadow: None };
            }
            let shape = match ty {
                "ellipse" => {
                    // Present, or previewed by a gesture that will add it.
                    let arc = ["arc.start", "arc.sweep", "arc.inner"].iter().any(|l| r.get(l).is_some()).then(|| [r.num("arc.start", 0.0), r.num("arc.sweep", std::f32::consts::TAU), r.num("arc.inner", 0.0)]);
                    Shape2d::Ellipse { rx: r.num("radius.rx", 50.0), ry: r.num("radius.ry", 50.0), arc }
                }
                "path" => {
                    use iron_document::contour;
                    // A packed path's outlines are cached with its value.
                    let geometry = contour::geometry(store, id);
                    if let Some(s) = geometry.series() {
                        Shape2d::Series(s.clone())
                    } else {
                        let fill = geometry.fill_outline();
                        let fill = (!fill.elements().is_empty() && (r.color("fill.color").is_some() || r.color("gradient.start").is_some())).then(|| fill.clone());
                        let even_odd = contour::fill_rule(store, id) == contour::FillRule::EvenOdd;
                        Shape2d::Path { outline: geometry.outline().clone(), fill, even_odd }
                    }
                }
                "text" => {
                    let m = iron_document::text::measure(store, id);
                    let glyphs = if m.offset == kurbo::Vec2::ZERO { m.layout.outline.clone() } else { std::sync::Arc::new(kurbo::Affine::translate(m.offset) * &*m.layout.outline) };
                    Shape2d::Text { w: m.frame.width() as f32, h: m.frame.height() as f32, glyphs, paints: m.layout.paints.clone(), layout: m.layout.clone(), offset: [m.offset.x as f32, m.offset.y as f32] }
                }
                "table" => {
                    let decor = store.table_grid(id).map(|g| iron_document::table::decor(store, id, g)).unwrap_or_default();
                    Shape2d::Table { w: r.num("size.w", 0.0), h: r.num("size.h", 0.0), decor: std::sync::Arc::new(decor) }
                }
                "slider" => {
                    let (min, max) = (r.num("slider.min", 0.0), r.num("slider.max", 1.0));
                    let value = store.presented_number(iron_document::Leaf { node: id, path: "slider.value".parse().unwrap() }).unwrap_or(0.0) as f32;
                    let t = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
                    Shape2d::Slider { w: r.num("size.w", 200.0), h: r.num("size.h", 24.0), t }
                }
                _ => Shape2d::Rect { w: r.num("size.w", 100.0), h: r.num("size.h", 100.0), radii: ["tl", "tr", "br", "bl"].map(|c| r.num(&format!("corners.{c}"), 0.0)) },
            };
            let shape = trimmed(r, shape);
            let fill = r.color("fill.color").map(|mut c| {
                c[3] *= r.num("fill.opacity", 1.0);
                c
            });
            // A stroke with no width or no alpha draws nothing, but would
            // still cost its outline (a dash pattern's dashes, each one
            // stroked): ~40 µs a dashed circle (the vias chat's pad halos,
            // run-iron SKILL.md).
            let stroke = r.color("stroke.color").filter(|c| c[3] > 0.0).map(|c| (c, stroke_style(store, id))).filter(|(_, s)| s.width > 0.0 && s.width.is_finite());
            let shadow = r.color("shadow.color").map(|color| Shadow2d { color, dx: r.num("shadow.dx", 0.0), dy: r.num("shadow.dy", 4.0), std_dev: r.num("shadow.blur", 4.0).max(0.0) * 0.5 });
            Doc2d { shape, fill, stroke, shadow }
        }
    }
}

/// A shape whose `trim` cuts its outline (After Effects' Trim Paths,
/// plans/specs/wires-and-formulas.md §5): drawn as a path whose stroked
/// outline is the kept part and whose fill is the whole shape. Untrimmed
/// shapes, and ellipse arcs, are left as they are.
fn trimmed(r: &Reader, shape: Shape2d) -> Shape2d {
    if r.get("trim.end").is_none() {
        return shape;
    }
    let (start, end, offset) = (r.num("trim.start", 0.0) as f64, r.num("trim.end", 1.0) as f64, r.num("trim.offset", 0.0) as f64);
    if start <= 0.0 && end >= 1.0 {
        return shape;
    }
    let mode = iron_document::geometry::TrimMode::named(&r.str("trim.mode").unwrap_or_default());
    let cut = |outline: &kurbo::BezPath| std::sync::Arc::new(iron_document::geometry::trim(outline, start, end, offset, mode));
    match shape {
        Shape2d::Series(s) => Shape2d::Path { outline: cut(s.fallback().outline()), fill: None, even_odd: false },
        Shape2d::Path { outline, fill, even_odd } => Shape2d::Path { outline: cut(&outline), fill, even_odd },
        Shape2d::Rect { w, h, radii } => {
            let anchors = iron_document::shape::rect_outline(w as f64, h as f64, radii.map(f64::from));
            let whole = iron_document::geometry::Geometry::new(vec![iron_document::geometry::PackedContour { closed: true, anchors }]).outline().clone();
            Shape2d::Path { outline: cut(&whole), fill: Some(whole), even_odd: false }
        }
        Shape2d::Ellipse { rx, ry, arc: None } => {
            use kurbo::Shape as _;
            let whole = std::sync::Arc::new(kurbo::Ellipse::new((0.0, 0.0), (rx as f64, ry as f64), 0.0).to_path(0.05));
            Shape2d::Path { outline: cut(&whole), fill: Some(whole), even_odd: false }
        }
        other => other,
    }
}

/// Resolved-value reads for one node, with defaults for absent components.
struct Reader<'a> {
    store: &'a Store,
    id: NodeId,
}

impl Reader<'_> {
    fn get(&self, leaf: &str) -> Option<Value> {
        let path: LeafPath = leaf.parse().expect("declared leaf");
        self.store.resolved(self.id, path)
    }

    fn num(&self, leaf: &str, default: f32) -> f32 {
        self.get(leaf).and_then(|v| v.as_f64()).map(|n| n as f32).unwrap_or(default)
    }

    fn color(&self, leaf: &str) -> Option<[f32; 4]> {
        self.get(leaf).and_then(|v| v.as_color())
    }

    fn str(&self, leaf: &str) -> Option<String> {
        self.get(leaf).and_then(|v| v.as_str().map(str::to_owned))
    }

    /// The node's world pose in its composition's 3D space, from the store
    /// (`Store::world_affine3`): every live ancestor's `transform3d` then its
    /// own. Bevy receives it and never propagates it.
    fn global_3d(&self) -> GlobalTransform {
        let c = self.store.world_affine3(self.id).to_cols().map(|v| v as f32);
        GlobalTransform::from(bevy::math::Affine3A::from_cols_array(&c))
    }

    /// The same pose as a `Transform` and a `GlobalTransform` pair.
    fn pose_3d(&self) -> (Transform, GlobalTransform) {
        let global = self.global_3d();
        (Transform::from_matrix(Mat4::from(global.affine())), global)
    }
}

fn uv_debug_texture() -> Image {
    const TEXTURE_SIZE: usize = 8;
    let mut palette: [u8; 32] = [
        255, 102, 159, 255, 255, 159, 102, 255, 236, 255, 102, 255, 121, 255, 102, 255, 102, 255, 198, 255, 102, 198,
        255, 255, 121, 102, 255, 255, 236, 102, 255, 255,
    ];
    let mut texture_data = [0; TEXTURE_SIZE * TEXTURE_SIZE * 4];
    for y in 0..TEXTURE_SIZE {
        let offset = TEXTURE_SIZE * y * 4;
        texture_data[offset..(offset + TEXTURE_SIZE * 4)].copy_from_slice(&palette);
        palette.rotate_right(4);
    }
    Image::new_fill(
        Extent3d { width: TEXTURE_SIZE as u32, height: TEXTURE_SIZE as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &texture_data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Whether a node sits in a 3D composition.
fn in_3d(store: &Store, id: NodeId) -> bool {
    composition::composition_of(store.tree(), id).and_then(|c| composition::dims(store.tree(), c)) == Some(Dims::Three)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn mesh_finish_keeps_look_defaults_and_bounds_the_material_cache() {
        assert_eq!(Look::Matte.finish(None, Some(f64::NAN)), [700, 0]);
        assert_eq!(Look::Glass.finish(None, None), [60, 0]);
        assert_eq!(Look::Matte.finish(Some(-2.0), Some(9.0)), [0, 1000]);
        assert_eq!(Look::Unlit.finish(Some(0.3), Some(0.4)), [0, 0]);
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<MeshMaterials>();
        world.run_system_once(setup_mesh_assets).unwrap();
        let default = world.resource::<MeshAssets>().material.clone();
        let spawn = |world: &mut World, finish| world.spawn((MeshMaterial3d(default.clone()), MeshColor([1.0, 0.0, 0.0, 1.0], Look::Matte, finish))).id();
        let a = spawn(&mut world, [250, 1000]);
        let b = spawn(&mut world, [250, 1000]);
        let c = spawn(&mut world, Look::Matte.finish(None, None));
        world.run_system_once(assign_mesh_materials).unwrap();
        let handle = |world: &World, e| world.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0.clone();
        assert_eq!(handle(&world, a), handle(&world, b));
        let material = world.resource::<Assets<StandardMaterial>>().get(&handle(&world, a)).unwrap();
        assert_eq!((material.perceptual_roughness, material.metallic), (0.25, 1.0));
        let material = world.resource::<Assets<StandardMaterial>>().get(&handle(&world, c)).unwrap();
        assert_eq!((material.perceptual_roughness, material.metallic), (0.7, 0.0));
        for roughness in 0..=1000 {
            for metallic in [0, 1] {
                spawn(&mut world, [roughness, metallic]);
            }
        }
        world.run_system_once(assign_mesh_materials).unwrap();
        assert!(world.resource::<MeshMaterials>().0.len() <= MESH_MATERIALS_MAX);
    }

    #[test]
    fn indexed_geometry_shares_arc_buffers_and_matches_indexed_mesh() {
        use iron_document::{Actor, Dim, Op, Slot, TransactionInput, edit};

        assert_eq!(MeshAsset::from_name(MeshAsset::INDEXED_NAME), MeshAsset::Indexed);
        assert_eq!(MeshAsset::from_name("cube"), MeshAsset::Cube);
        assert_eq!(MeshAsset::from_name("unknown"), MeshAsset::Torus);

        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
            { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": { "name": "m", "mesh.asset": MeshAsset::INDEXED_NAME } },
        ])).unwrap();
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let id = plan.aliases["$m"];
        assert_eq!(validate_indexed_geometry(&store, id).err(), Some(IndexedGeometryError::NotRecord));
        let set = |store: &mut Store, geom: Value| {
            store.apply(TransactionInput {
                label: "g".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
                ops: vec![Op::Set { id, path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(geom) }],
            }).unwrap();
        };
        let series = |data: Vec<f64>| Value::series(data, Dim::NONE);
        set(&mut store, Value::record(MeshAsset::INDEXED_NAME, [
            ("positions", series(vec![1.0, 2.0, -3.0, 5.0, 2.0, -3.0, 1.0, 6.0, 1.0, 5.0, 6.0, 1.0])),
            ("indices", series(vec![0.0, 1.0, 2.0, 1.0, 3.0, 2.0])),
            ("normals", series(vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0])),
            ("colors", series(vec![1.0; 16])),
        ]));

        let resolved = store.resolved(id, "mesh.geometry".parse().unwrap()).unwrap();
        let geom = validate_indexed_geometry(&store, id).unwrap();
        assert!(std::sync::Arc::ptr_eq(&geom.positions, resolved.field("positions").unwrap().as_series().unwrap().0));
        assert!(std::sync::Arc::ptr_eq(&geom.indices, resolved.field("indices").unwrap().as_series().unwrap().0));
        assert!(std::sync::Arc::ptr_eq(geom.normals.as_ref().unwrap(), resolved.field("normals").unwrap().as_series().unwrap().0));
        assert!(std::sync::Arc::ptr_eq(geom.colors.as_ref().unwrap(), resolved.field("colors").unwrap().as_series().unwrap().0));

        let (mesh, bounds, center) = indexed_mesh(&store, id).unwrap();
        assert_eq!(geom.bounds, bounds);
        assert_eq!(geom.center, center);
        assert_eq!(center, Vec3::new(3.0, 4.0, -1.0));
        let mesh_tris: Vec<[Vec3; 3]> = mesh.triangles().unwrap().map(|t| t.vertices).collect();
        let geom_tris: Vec<[Vec3; 3]> = geom.triangles().collect();
        assert_eq!(geom_tris, mesh_tris);

        // Extreme finite f32 positions keep finite bounds without overflowing `max - min`.
        set(&mut store, Value::record(MeshAsset::INDEXED_NAME, [
            ("positions", series(vec![-3e38, 0.0, 0.0, 3e38, 0.0, 0.0, 0.0, 1.0, 0.0])),
            ("indices", series(vec![0.0, 1.0, 2.0])),
        ]));
        let extreme = validate_indexed_geometry(&store, id).unwrap();
        assert!(extreme.bounds.half_size.is_finite() && extreme.center.is_finite());

        let valid_pos = series(vec![0.0; 9]);
        let valid_idx = series(vec![0.0, 1.0, 2.0]);
        for (invalid, expected) in [
            (Value::Number(0.0), IndexedGeometryError::NotRecord),
            (Value::Number(f64::NAN), IndexedGeometryError::NotRecord),
            (Value::record(MeshAsset::INDEXED_NAME, [("indices", valid_idx.clone())]), IndexedGeometryError::BadBuffer("positions")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone())]), IndexedGeometryError::BadBuffer("indices")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", series(vec![1.0; 6])), ("indices", valid_idx.clone())]), IndexedGeometryError::BadLength { field: "positions", len: 6 }),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", series(vec![0.0; MAX_INDEXED_POSITIONS + 3])), ("indices", valid_idx.clone())]), IndexedGeometryError::BadLength { field: "positions", len: MAX_INDEXED_POSITIONS + 3 }),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", series(vec![0.0; MAX_INDEXED_INDICES + 3]))]), IndexedGeometryError::BadLength { field: "indices", len: MAX_INDEXED_INDICES + 3 }),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", series(vec![1e60; 9])), ("indices", valid_idx.clone())]), IndexedGeometryError::NonFinite("positions")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", series(vec![0.0, 1.0, 1.5]))]), IndexedGeometryError::InvalidIndex),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", series(vec![0.0, 1.0, f64::NAN]))]), IndexedGeometryError::InvalidIndex),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", series(vec![0.0, 1.0, 3.0]))]), IndexedGeometryError::IndexOutOfRange { index: 3, vertices: 3 }),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", valid_idx.clone()), ("normals", Value::list(vec![]))]), IndexedGeometryError::BadBuffer("normals")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", valid_idx.clone()), ("normals", Value::Number(f64::NAN))]), IndexedGeometryError::BadBuffer("normals")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", valid_idx.clone()), ("normals", series(vec![f64::NAN; 9]))]), IndexedGeometryError::NonFinite("normals")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", valid_idx.clone()), ("colors", Value::list(vec![]))]), IndexedGeometryError::BadBuffer("colors")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos.clone()), ("indices", valid_idx.clone()), ("colors", Value::Str("red".into()))]), IndexedGeometryError::BadBuffer("colors")),
            (Value::record(MeshAsset::INDEXED_NAME, [("positions", valid_pos), ("indices", valid_idx), ("colors", series(vec![-0.1; 12]))]), IndexedGeometryError::ColorOutOfRange),
        ] {
            set(&mut store, invalid);
            assert_eq!(validate_indexed_geometry(&store, id).err(), Some(expected.clone()));
            assert_eq!(indexed_mesh(&store, id).err(), Some(expected));
        }
    }
}
