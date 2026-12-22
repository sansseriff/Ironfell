//! Coordinate spaces, painter order and cache ownership for retained layers.

use bevy::prelude::*;

/// The coordinate space a layer's commands are authored in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerSpace {
    /// Window pixels, top-left origin, y-down. What the overlays and panels use.
    Screen,
    /// World units, y-up, positioned by the entity's `Transform`.
    World,
}

/// Marks an entity as a 2D vector layer and fixes its place in painter order.
///
/// `order` is explicit because the previous arrangement left every screen-space
/// scene at `z = 0`, where relative draw order was undefined and depended on
/// entity iteration. Two layers must not share an order.
#[derive(Component, Clone, Copy, Debug)]
#[require(Transform)]
pub struct VectorLayer {
    pub space: LayerSpace,
    pub order: i32,
    /// Painter order among layers sharing `order` in one view: a 2D panel's
    /// chunks (plans/specs/render-cache.md §4).
    pub sub: u32,
    /// For a screen layer, the map from the space its commands are authored
    /// in to window px: identity for layers authored in window px, a view's
    /// pan and zoom for a chunk authored in its composition's space. A pan
    /// changes this, not the commands.
    pub affine: kurbo::Affine,
    /// The view this layer renders into on its own (an entity carrying
    /// [`VectorView`]); `None` draws into the window-sized target.
    pub view: Option<Entity>,
    /// A stable key for content whose pixels the backend may cache: a
    /// document chunk (plans/specs/render-cache.md §5). Equal keys mean the
    /// same content, so views showing it share its tiles. `None` is always
    /// drawn live.
    pub cache: Option<u64>,
}

/// A rectangle of the window whose layers render into a texture of their
/// own, sized to it, and are pasted back texel for pixel
/// (plans/specs/view-textures.md). Screen layers keep window coordinates; the
/// backend offsets them by `pos`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VectorView {
    pub pos: UVec2,
    pub size: UVec2,
}

/// A [`VectorView`] whose texture is used elsewhere (a 2D composition on a
/// plane in 3D) rather than pasted into the window.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Offscreen;

/// A [`VectorView`] for editor feedback (hover, selection, grips, marquee),
/// pasted above the ordinary views. Its own texture means a feedback change
/// re-encodes only the feedback, never the content beneath it
/// (plans/rendering/architecture.md §5).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Overlay;

impl VectorLayer {
    pub fn screen(order: i32) -> Self {
        Self {
            space: LayerSpace::Screen,
            order,
            sub: 0,
            affine: kurbo::Affine::IDENTITY,
            view: None,
            cache: None,
        }
    }

    /// Render into `view`'s own texture instead of the window-sized one.
    pub fn in_view(mut self, view: Entity) -> Self {
        self.view = Some(view);
        self
    }

    pub fn world(order: i32) -> Self {
        Self {
            space: LayerSpace::World,
            order,
            sub: 0,
            affine: kurbo::Affine::IDENTITY,
            view: None,
            cache: None,
        }
    }
}

/// Painter order for the layers this app draws.
///
/// Kept in one place so the stacking is reviewable, rather than being implied by
/// spawn order across five modules.
pub mod order {
    pub const UI_PANELS: i32 = 0;
    /// All document 2D nodes, in document preorder (see `document_bridge::render`).
    pub const DOCUMENT_2D: i32 = 20;
    /// Editor feedback over a 2D panel, in the panel's [`super::Overlay`] view.
    pub const EDITOR_OVERLAY: i32 = 30;
    /// Alpha stress fixture (`?bevy=alpha`), drawn above everything else.
    pub const ALPHA_STRESS_STATIC: i32 = 70;
    pub const ALPHA_STRESS_ANIMATED: i32 = 71;
    /// Opt-in filming panel's render-only pointer marker.
    pub const LATENCY_FILM: i32 = 80;
}
