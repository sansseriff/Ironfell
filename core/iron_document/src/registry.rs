//! The node-type registry: one table read by the validator, the reconciler,
//! the model-facing manifest and the DOM host (plans/specs/document-spine.md §5.7).
//!
//! Adding a node type is a Rust change. That is the correct place for it: the
//! vocabulary is code, the bindings over it are data (doc 02 §9.6). The
//! registry holds *primitives only* (entity-composition-model.md §4.2):
//! domain things such as a bar chart, a laser or a fiber are definitions in
//! the document's library, built from these primitives.

use crate::facet::FacetKind;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeId(u16);

/// Which renderer materialises a node by default (§4).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Host {
    Canvas,
    Dom,
}

impl Host {
    pub fn name(self) -> &'static str {
        match self {
            Host::Canvas => "canvas",
            Host::Dom => "dom",
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub enum ChildPolicy {
    None,
    Any,
    Only(&'static [&'static str]),
}

pub struct TypeSpec {
    pub name: &'static str,
    /// Allowed facets, with whether each is required on create.
    pub facets: &'static [(FacetKind, bool)],
    pub default_host: Host,
    pub children: ChildPolicy,
}

use FacetKind as K;

static TYPES: &[TypeSpec] = &[
    TypeSpec {
        name: "group",
        facets: &[(K::Name, false), (K::Transform2d, false), (K::Transform3d, false),
 (K::Constraints, false), (K::Axis, false), (K::Track, false), (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false), (K::GroupClip, false), (K::Host, false), (K::Layout, false), (K::Size, false), (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false), (K::Repeat, false), (K::Item, false), (K::When, false), (K::Selection, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Any,
    },
    TypeSpec {
        name: "rect",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::Size, true),
            (K::Corners, false),
            (K::Fill, false),
            (K::Gradient, false),
            (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false),
            (K::Stroke, false),
            (K::Trim, false),
            (K::Shadow, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A grid of values drawn as one image (bitter-lesson BL-6): a lattice,
    // a heatmap. Its box is `size`; each of `cols`×`rows` cells one texel.
    TypeSpec {
        name: "raster",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::Size, true),
            (K::Raster, true),
            (K::Frame, false),
            (K::Appearance, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // Centred on its origin; a circle is an ellipse with equal radii, as in
    // Figma (the type was `circle`, with one radius, before schema 4).
    TypeSpec {
        name: "ellipse",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::Radius, true),
            (K::Arc, false),
            (K::Fill, false),
            (K::Gradient, false),
            (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false),
            (K::Stroke, false),
            (K::Trim, false),
            (K::Shadow, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // Text (plans/specs/text.md): origin at the box's top-left, like a
    // rect. `size` matters only when `text.sizing` is not `auto_width`.
    TypeSpec {
        name: "text",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::Text, true),
            (K::Font, true),
            (K::Size, false),
            (K::Fill, false),
            (K::Gradient, false),
            (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false),
            (K::Stroke, false),
            (K::Shadow, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A table (plans/specs/layout-and-tables.md §3): its rows, each holding
    // its cells (text); it draws its bands and lines under them.
    TypeSpec {
        name: "table",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::Table, true),
            (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
            (K::Rules, false),
            (K::Fill, false),
            (K::Size, false),
            (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["row"]),
    },
    // A table's row: its cells, left to right. It has no placement of its
    // own (layout places the cells), so it is never drawn or selected.
    TypeSpec {
        name: "row",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["text"]),
    },
    // A path (roadmap stage E): its outlines are `contour` children, so it
    // can have holes (schema 5; before, its points were its children).
    TypeSpec {
        name: "path",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::PathShape, true),
            (K::Fill, false),
            (K::Gradient, false),
            (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false),
            (K::Stroke, false),
            (K::Trim, false),
            (K::Shadow, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["contour"]),
    },
    // One outline of a path: its points, in order. No transform: its points
    // are in the path's space.
    TypeSpec {
        name: "contour",
        facets: &[(K::Contour, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["point"]),
    },
    // One anchor of a contour, in the path's space, with its handles.
    TypeSpec {
        name: "point",
        facets: &[(K::Transform2d, true), (K::Handles, false), (K::Name, false), (K::Attachment, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "mesh",
        facets: &[(K::Transform3d, true), (K::Mesh, true), (K::Fill, false), (K::Name, false),
            (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A line through points in 3D (bitter-lesson BL-6): a ray bundle's rays.
    TypeSpec {
        name: "line3",
        facets: &[(K::Transform3d, true), (K::Line3, true), (K::Fill, false), (K::Name, false),
            (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "slider",
        facets: &[
            (K::Transform2d, true),
            (K::Constraints, false),
            (K::Slider, true),
            (K::Size, false),
            (K::Name, false),
            (K::Host, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // Definitions as data (entity-composition-model.md §4): the structural
    // types a library is made of. None of them is drawn.
    TypeSpec {
        name: "library",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["definition", "context", "code_model"]),
    },
    // Colour tokens (palette.rs): a palette root holds named tokens, each a
    // light and a dark colour; formulas read them as `@name`.
    TypeSpec {
        name: "palette",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["token"]),
    },
    TypeSpec {
        name: "token",
        facets: &[(K::Name, true), (K::Token, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A document's context (contexts.md §2.2): rules over the built-in
    // ones, in a library. Behaviour, never drawn.
    TypeSpec {
        name: "context",
        facets: &[(K::ContextDef, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "definition",
        facets: &[(K::Name, true), (K::Import, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["port_spec", "equation", "template", "entity", "connection", "channel", "machine", "let", "trace", "accumulate", "query", "code_model"]),
    },
    // A component's state machine (plans/specs/machines.md), named for the
    // `in` port whose value is its state: definition data a player reads.
    TypeSpec {
        name: "machine",
        facets: &[(K::Name, true), (K::Machine, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["state", "patch", "transition"]),
    },
    // A state: a name, one value of the machine's axis. What it looks like
    // is the patches covering it (variation.rs).
    TypeSpec {
        name: "state",
        facets: &[(K::Name, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // Channel values (args) set in some of a machine's states.
    TypeSpec {
        name: "patch",
        facets: &[(K::Patch, true), (K::Args, false), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "transition",
        facets: &[(K::Transition, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["tween"]),
    },
    TypeSpec {
        name: "tween",
        facets: &[(K::Tween, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A named value (plans/specs/repeat.md §7): a binding computed once
    // for others to read. Never drawn.
    TypeSpec {
        name: "let",
        facets: &[(K::Name, false), (K::Let, true), (K::Selection, false), (K::Slot, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A value's recent past, and a value stepped by its own formula
    // (step.rs). Never drawn.
    TypeSpec {
        name: "trace",
        facets: &[(K::Name, false), (K::Trace, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A question to a Model (query.rs). Never drawn.
    TypeSpec {
        name: "query",
        facets: &[(K::Name, false), (K::Query, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A code model (code-model-experiment.md): a query whose Model is the
    // program in `query.source` (`query.model` `code:js`), run by the host
    // in a sandbox. Never drawn: its scene is a repeat group reading its value.
    TypeSpec {
        name: "code_model",
        facets: &[(K::Name, false), (K::Query, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "accumulate",
        facets: &[(K::Name, false), (K::Accumulate, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // An action (reactivity.md §5.2): what an event writes. Never drawn.
    TypeSpec {
        name: "on",
        facets: &[(K::Name, false), (K::On, true), (K::Write, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["set"]),
    },
    // One of an action's writes, when it has more than one.
    TypeSpec {
        name: "set",
        facets: &[(K::Name, false), (K::Write, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A number a machine moves; copied onto each instance like a port.
    TypeSpec {
        name: "channel",
        facets: &[(K::Name, true), (K::Channel, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A template: its subtree is what an instance copies.
    TypeSpec {
        name: "template",
        // `size`: the picture's default box; parts bind to it, and each
        // sized `use` holds its own (plans/specs/plot.md §3).
        facets: &[(K::Template, true), (K::Name, false), (K::Size, false), (K::ContextOf, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Any,
    },
    // The model tree (ECM §5): what things are, never drawn. A root.
    TypeSpec {
        name: "model",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["entity", "connection"]),
    },
    // A definition's port (ECM §6.1): instantiation copies it onto the
    // entity as a `port`, its behaviour binding rewritten.
    TypeSpec {
        name: "port_spec",
        facets: &[(K::Name, true), (K::Port, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "port",
        facets: &[(K::Name, true), (K::Port, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A behaviour equation over ports and parameters (ECM §6.1).
    TypeSpec {
        name: "equation",
        facets: &[(K::Equation, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // Two ports joined: two `connects` relations, ends `a` and `b`.
    TypeSpec {
        name: "connection",
        facets: &[(K::Connection, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // The session tier (plans/specs/panels-and-session.md): state that is not
    // content. Its ids come from their own range; it is never saved and
    // never in undo, and views of the document leave it out.
    TypeSpec {
        name: "session",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["selection", "clock"]),
    },
    // One viewer's selection: `selects` relations to the selected nodes,
    // in pick order.
    TypeSpec {
        name: "selection",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // One page's playhead (timeline.md §4.1, `EN-20`).
    TypeSpec {
        name: "clock",
        facets: &[(K::Clock, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // One diagram (ECM §5, §7): a root whose subtree one panel shows.
    TypeSpec {
        name: "composition",
        facets: &[(K::Name, true), (K::Composition, true), (K::Axis, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Any,
    },
    // One composition shown inside another (ECM §7.4). Placed by whichever
    // transform matches the parent composition's dimensions.
    TypeSpec {
        name: "embed",
        facets: &[
            // Placement first: a bare x, y, w or h on an embed means where
            // it sits, not its frame (`frame.x`), which is the less common.
            (K::Embed, true),
            (K::Transform2d, false),
            (K::Constraints, false),
            (K::Transform3d, false),
            (K::Size, false),
            (K::EmbedCamera, false),
            (K::Orbit, false),
            (K::Frame, false),
            (K::Name, false),
            (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false),
        ],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    TypeSpec {
        name: "light",
        facets: &[(K::Transform3d, true), (K::Light, true), (K::Name, false),
            (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A view into a 3D composition, for embeds that name it.
    TypeSpec {
        name: "camera",
        facets: &[(K::Transform3d, true), (K::Camera, true), (K::Name, false),
            (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A transform with nothing to draw: a pivot children hang off, and,
    // with an `anchor`, where a port sits on a picture.
    TypeSpec {
        name: "empty",
        facets: &[(K::Transform2d, false), (K::Transform3d, false), (K::Axis, false), (K::Anchor, false), (K::Name, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Any,
    },
    // A placed picture of a component (component-model.md §5.1): a group
    // whose children are its definition's template, expanded, never stored.
    TypeSpec {
        name: "use",
        facets: &[(K::Use, true), (K::Transform2d, false), (K::Transform3d, false),
 (K::Constraints, false), (K::Name, false), (K::Appearance, false),
            (K::Blur, false),
            (K::Mask, false), (K::Instance, false), (K::LayoutItem, false), (K::Slot, false), (K::Affords, false), (K::Interaction, false), (K::ContextOf, false), (K::Size, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Any,
    },
    // A per-instance change to what an instance derives
    // (component-model.md §5.3), a child of its entity or `use`.
    TypeSpec {
        name: "override",
        facets: &[(K::Override, true)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // An instance of a definition; its figures point at it with
    // `figures` relations. Its ports are children; `args` holds a value
    // per `in` port (component-model.md §4).
    TypeSpec {
        name: "entity",
        facets: &[(K::Instance, true), (K::Args, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["port", "equation", "override", "entity", "connection", "channel", "machine", "let", "trace", "accumulate", "query", "code_model"]),
    },
    // A relationship between operand nodes, solved in whatever direction a
    // drag chooses (constraint-system.md §4). Never materialised as content;
    // by convention a child of the group that owns the mechanism.
    TypeSpec {
        name: "constraint",
        facets: &[(K::Constraint, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
    // A narrative (narrative-panel.md): flowing text whose blocks refer to
    // the scope's nodes. Never drawn on a canvas; its panel is HTML.
    TypeSpec {
        name: "narrative",
        facets: &[(K::Narrative, false), (K::Name, false)],
        default_host: Host::Dom,
        children: ChildPolicy::Only(&["block"]),
    },
    TypeSpec {
        name: "block",
        facets: &[(K::Block, true), (K::RichText, true)],
        default_host: Host::Dom,
        children: ChildPolicy::None,
    },
    // Steps in the order they happen, whatever text speaks of them
    // (steps-in-the-document.md §1). Never drawn on a canvas.
    TypeSpec {
        name: "line",
        facets: &[(K::Name, false)],
        default_host: Host::Dom,
        children: ChildPolicy::Only(&["step"]),
    },
    TypeSpec {
        name: "step",
        facets: &[(K::Step, true), (K::Name, false)],
        default_host: Host::Dom,
        children: ChildPolicy::Only(&["change", "step"]),
    },
    TypeSpec {
        name: "change",
        facets: &[(K::Change, true)],
        default_host: Host::Dom,
        children: ChildPolicy::None,
    },
    // A page's clips (`EN-20`): a child of its composition, and only there.
    TypeSpec {
        name: "timeline",
        facets: &[(K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["clip"]),
    },
    TypeSpec {
        name: "clip",
        facets: &[(K::Timing, true), (K::Clip, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::Only(&["key"]),
    },
    // One keyframe of its clip (timeline.md §12.1).
    TypeSpec {
        name: "key",
        facets: &[(K::Key, true), (K::Name, false)],
        default_host: Host::Canvas,
        children: ChildPolicy::None,
    },
];

impl TypeId {
    pub fn lookup(name: &str) -> Option<TypeId> {
        TYPES
            .iter()
            .position(|t| t.name == name)
            .map(|i| TypeId(i as u16))
    }

    pub fn spec(self) -> &'static TypeSpec {
        &TYPES[self.0 as usize]
    }

    pub fn name(self) -> &'static str {
        self.spec().name
    }

    pub fn all() -> impl Iterator<Item = TypeId> {
        (0..TYPES.len()).map(|i| TypeId(i as u16))
    }
}

impl TypeSpec {
    pub fn allows(&self, kind: FacetKind) -> bool {
        self.facets.iter().any(|(k, _)| *k == kind)
    }

    pub fn requires(&self, kind: FacetKind) -> bool {
        self.facets.iter().any(|(k, req)| *k == kind && *req)
    }

    pub fn required(&self) -> impl Iterator<Item = FacetKind> + '_ {
        self.facets.iter().filter(|(_, r)| *r).map(|(k, _)| *k)
    }

    /// Types that only exist as roots: the model tree and compositions.
    pub fn root_only(&self) -> bool {
        matches!(self.name, "model" | "composition" | "session")
    }

    /// Types that may be a top-level root (`EN-18`; the user, 2026-11-29):
    /// pages, the model, the library, the palette, the session, narratives, lines
    /// and document variables. Anything drawn needs the 2D or 3D space of a
    /// page, so a shape is never a root; nor is a timeline, which is a
    /// page's own (`EN-20`).
    pub fn may_be_root(&self) -> bool {
        matches!(self.name, "composition" | "model" | "library" | "palette" | "session" | "narrative" | "line" | "let")
    }

    pub fn admits_child(&self, child: TypeId) -> bool {
        if child.spec().root_only() {
            return false;
        }
        match self.children {
            ChildPolicy::None => false,
            ChildPolicy::Any => true,
            ChildPolicy::Only(names) => names.contains(&child.name()),
        }
    }
}

/// A JSON description of every type and facet: the single source for the
/// model's manifest, its tool schemas, and the DOM host's registry.
pub fn schema_json() -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let mut facets = Map::new();
    let mut options = Map::new();
    for kind in FacetKind::ALL {
        for (n, _) in kind.fields() {
            if let Some(o) = kind.options(n) {
                options.insert(format!("{}.{n}", kind.name()), json!(o));
            }
        }
        let mut fields: Map<String, Value> = kind
            .fields()
            .iter()
            .map(|(n, k)| ((*n).to_owned(), json!(k.name())))
            .collect();
        if kind.is_dynamic() {
            // Fields come from the definition; `*` tells the model surface
            // to accept any name at kind `any`.
            fields.insert("*".to_owned(), json!("any"));
        }
        facets.insert(kind.name().to_owned(), Value::Object(fields));
    }
    let mut types = Map::new();
    for ty in TypeId::all() {
        let spec = ty.spec();
        let children = match spec.children {
            ChildPolicy::None => json!("none"),
            ChildPolicy::Any => json!("any"),
            ChildPolicy::Only(names) => json!(names),
        };
        types.insert(
            spec.name.to_owned(),
            json!({
                "facets": spec.facets.iter().map(|(k, req)| json!({"kind": k.name(), "required": req})).collect::<Vec<_>>(),
                "default_host": spec.default_host.name(),
                "root_only": spec.root_only(),
                "children": children,
            }),
        );
    }
    // What a context may declare (contexts.md §2.6): the manifest's
    // CONTEXTS section, as NODE TYPES comes from the types.
    let contexts: Vec<Value> = crate::contexts::FIELDS
        .iter()
        .map(|f| json!({"field": format!("{}.{}", f.domain, f.name), "options": f.options, "doc": f.doc}))
        .collect();
    // The standard components a model may place as `std:<key>`
    // (`compose.rs`), read from the definitions they build.
    let standard: Vec<Value> = crate::standard::interfaces()
        .into_iter()
        .map(|(key, ports)| json!({"key": key, "ports": ports.iter().map(|p| json!({"name": p.name, "dir": p.dir, "kind": p.kind, "default": p.default})).collect::<Vec<_>>()}))
        .collect();
    json!({ "facets": facets, "types": types, "options": options, "contexts": contexts, "standard": standard })
}

impl fmt::Display for TypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Debug for TypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TypeId({})", self.name())
    }
}

impl Serialize for TypeId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for TypeId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        TypeId::lookup(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown node type {s:?}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_consistent() {
        for ty in TypeId::all() {
            let spec = ty.spec();
            assert_eq!(TypeId::lookup(spec.name), Some(ty));
            if let ChildPolicy::Only(names) = spec.children {
                for n in names {
                    assert!(
                        TypeId::lookup(n).is_some(),
                        "{} admits unknown child {n}",
                        spec.name
                    );
                }
            }
        }
        assert!(
            TypeId::lookup("timeline")
                .unwrap()
                .spec()
                .admits_child(TypeId::lookup("clip").unwrap())
        );
        assert!(
            !TypeId::lookup("rect")
                .unwrap()
                .spec()
                .admits_child(TypeId::lookup("rect").unwrap())
        );
        let schema = schema_json();
        assert!(schema["types"]["rect"]["facets"].is_array());
        assert_eq!(schema["facets"]["transform2d"]["x"], "number");
    }
}
