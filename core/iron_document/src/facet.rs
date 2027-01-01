//! Typed authored facets and leaf paths.
//!
//! Facets are Rust structs, not JSON bags, because the reconciler, the
//! floor and the layout solver all need typed access. Every field is a
//! [`Slot`], so any field can later become bound or animated without changing
//! its address. A leaf is addressed as `facet.field`, e.g. `transform2d.x`
//! (plans/specs/document-spine.md §5.3).
//!
//! The file format stays generic JSON regardless: each facet serialises as
//! an object of its fields.
//!
//! One facet, `args`, has fields known only at run time: the `in` ports a
//! definition declares (component-model.md §4). Its field names
//! are interned (`sym.rs`) so a `LeafPath` into it is as `Copy` as any other.

use crate::sym::intern;
use crate::value::{Slot, Value, ValueKind};
use std::collections::BTreeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Implemented by every facet struct. `KIND` and `FIELDS` are what the
/// registry, the validator and the view renderer read.
pub trait LeafStruct: Sized + Default + Clone {
    const KIND: FacetKind;
    const FIELDS: &'static [(&'static str, ValueKind)];
    /// The values an `Enum` field takes, for the fields that list them.
    const OPTIONS: &'static [(&'static str, &'static [&'static str])];
    fn get(&self, field: &str) -> Option<&Slot>;
    fn get_mut(&mut self, field: &str) -> Option<&mut Slot>;
    fn wrap(self) -> Facet;
    fn unwrap_ref(c: &Facet) -> Option<&Self>;
}

macro_rules! facets {
    ( $( $(#[$m:meta])* $variant:ident / $json:literal => $name:ident {
          $( $field:ident : $vk:ident = $default:expr $( => [ $( $opt:literal ),* ] )? ),* $(,)?
      } )*
      @dynamic { $( $(#[$dm:meta])* $dvariant:ident / $djson:literal => $dname:ident )* }
    ) => {
        $(
            $(#[$m])*
            #[derive(Clone, Debug, PartialEq)]
            pub struct $name { $( pub $field: Slot, )* }

            impl Default for $name {
                fn default() -> Self {
                    Self { $( $field: ($default).into(), )* }
                }
            }

            impl LeafStruct for $name {
                const KIND: FacetKind = FacetKind::$variant;
                const FIELDS: &'static [(&'static str, ValueKind)] =
                    &[ $( (stringify!($field), ValueKind::$vk), )* ];
                const OPTIONS: &'static [(&'static str, &'static [&'static str])] =
                    &[ $( $( (stringify!($field), &[ $( $opt ),* ]), )? )* ];
                fn get(&self, field: &str) -> Option<&Slot> {
                    match field { $( stringify!($field) => Some(&self.$field), )* _ => None }
                }
                fn get_mut(&mut self, field: &str) -> Option<&mut Slot> {
                    match field { $( stringify!($field) => Some(&mut self.$field), )* _ => None }
                }
                fn wrap(self) -> Facet { Facet::$variant(Box::new(self)) }
                fn unwrap_ref(c: &Facet) -> Option<&Self> {
                    match c { Facet::$variant(v) => Some(&**v), _ => None }
                }
            }
        )*

        /// The kind of a facet, i.e. which struct it is.
        #[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum FacetKind { $( $variant, )* $( $dvariant, )* }

        impl FacetKind {
            pub const ALL: &'static [FacetKind] = &[ $( FacetKind::$variant, )* $( FacetKind::$dvariant, )* ];

            pub fn name(self) -> &'static str {
                match self { $( FacetKind::$variant => $json, )* $( FacetKind::$dvariant => $djson, )* }
            }

            pub fn from_name(s: &str) -> Option<FacetKind> {
                match s { $( $json => Some(FacetKind::$variant), )* $( $djson => Some(FacetKind::$dvariant), )* _ => None }
            }

            /// The compile-time fields. Empty for a dynamic facet, whose
            /// fields are per instance: see [`Facet::field_names`].
            pub fn fields(self) -> &'static [(&'static str, ValueKind)] {
                match self { $( FacetKind::$variant => <$name as LeafStruct>::FIELDS, )* $( FacetKind::$dvariant => &[], )* }
            }

            /// The values an `Enum` field takes, where the schema lists
            /// them (the inspector's choices, the manifest's).
            pub fn options(self, field: &str) -> Option<&'static [&'static str]> {
                let all: &[(&str, &[&str])] = match self { $( FacetKind::$variant => <$name as LeafStruct>::OPTIONS, )* $( FacetKind::$dvariant => &[], )* };
                all.iter().find(|(f, _)| *f == field).map(|(_, o)| *o)
            }
            /// Whether this facet's fields come from the document rather
            /// than from this table.
            pub fn is_dynamic(self) -> bool {
                match self { $( FacetKind::$variant => false, )* $( FacetKind::$dvariant => true, )* }
            }

            pub fn default_facet(self) -> Facet {
                match self {
                    $( FacetKind::$variant => Facet::$variant(Box::default()), )*
                    $( FacetKind::$dvariant => Facet::$dvariant(Box::default()), )*
                }
            }
        }

        /// One authored facet of a node. Boxed, so a facet costs its own
        /// fields rather than the largest facet's (`font` has eleven; a
        /// `transform2d` five): a document holds hundreds of thousands.
        #[derive(Clone, Debug, PartialEq)]
        pub enum Facet { $( $variant(Box<$name>), )* $( $dvariant(Box<$dname>), )* }

        impl Facet {
            pub fn kind(&self) -> FacetKind {
                match self { $( Facet::$variant(_) => FacetKind::$variant, )* $( Facet::$dvariant(_) => FacetKind::$dvariant, )* }
            }

            pub fn get(&self, field: &str) -> Option<&Slot> {
                match self { $( Facet::$variant(v) => v.get(field), )* $( Facet::$dvariant(v) => v.get(field), )* }
            }

            fn get_mut(&mut self, field: &str) -> Option<&mut Slot> {
                match self { $( Facet::$variant(v) => v.get_mut(field), )* $( Facet::$dvariant(v) => v.get_mut(field), )* }
            }

            /// This facet's fields, in declaration (or, for a dynamic
            /// facet, name) order.
            pub fn field_names(&self) -> Vec<&'static str> {
                match self {
                    $( Facet::$variant(_) => <$name as LeafStruct>::FIELDS.iter().map(|(n, _)| *n).collect(), )*
                    $( Facet::$dvariant(v) => v.field_names(), )*
                }
            }
        }
    };
}

facets! {
    /// A human-readable name. Rendered as the `name` attribute in views.
    Name / "name" => Name { text: Str = Value::Str(String::new()) }

    /// Which renderer materialises this node: `canvas` or `dom`
    /// (plans/specs/document-spine.md §4). Absent means the type's default.
    Host / "host" => Host { mode: Enum = Value::Enum("canvas".to_owned()) => ["canvas", "dom"] }

    /// Document 2D space: y-down, origin top-left, matching SVG and the
    /// DisplayList seam. Scalars, not a vector, because they are the leaves a
    /// binding or a slider most often addresses individually.
    Transform2d / "transform2d" => Transform2d {
        x: Number = Value::Number(0.0),
        y: Number = Value::Number(0.0),
        rot: Number = Value::Number(0.0),
        sx: Number = Value::Number(1.0),
        sy: Number = Value::Number(1.0),
    }

    /// Each 3D placement axis can be bound, dragged or overridden independently.
    Transform3d / "transform3d" => Transform3d {
        x: Number = Value::Number(0.0),
        y: Number = Value::Number(0.0),
        z: Number = Value::Number(0.0),
        rx: Number = Value::Number(0.0),
        ry: Number = Value::Number(0.0),
        rz: Number = Value::Number(0.0),
        sx: Number = Value::Number(1.0),
        sy: Number = Value::Number(1.0),
        sz: Number = Value::Number(1.0),
    }

    Size / "size" => Size {
        w: Number = Value::Number(100.0),
        h: Number = Value::Number(100.0),
    }

    /// An ellipse's radii along its own x and y; equal for a circle. The
    /// ellipse is centred on its origin (SVG's `rx`, `ry`).
    Radius / "radius" => Radius {
        rx: Number = Value::Number(50.0),
        ry: Number = Value::Number(50.0),
    }

    /// A rect's corner radii, clockwise from the top-left. Each is clamped
    /// to half the shorter side when drawn, as in Figma.
    Corners / "corners" => Corners {
        tl: Number = Value::Number(0.0),
        tr: Number = Value::Number(0.0),
        br: Number = Value::Number(0.0),
        bl: Number = Value::Number(0.0),
    }

    /// Part of an ellipse (Figma's arc): from `start` through `sweep`
    /// radians, clockwise on screen from the +x axis, as angles of the
    /// ellipse's parameter; `inner` is the hole's radius as a fraction of
    /// the outer (0 a pie, above 0 a ring or a ring segment).
    Arc / "arc" => Arc {
        start: Number = Value::Number(0.0),
        sweep: Number = Value::Number(std::f64::consts::TAU),
        inner: Number = Value::Number(0.0),
    }

    /// A drop shadow under the shape (Figma's defaults): offset `dx`, `dy`
    /// in the parent's space, so it does not turn with the shape, and a
    /// `blur` radius (twice the Gaussian's standard deviation, as in CSS).
    Shadow / "shadow" => Shadow {
        color: Color = Value::Color([0.0, 0.0, 0.0, 0.25]),
        dx: Number = Value::Number(0.0),
        dy: Number = Value::Number(4.0),
        blur: Number = Value::Number(4.0),
    }

    /// A layer blur (Figma's): the node, and what it holds, drawn blurred
    /// by a Gaussian whose standard deviation is `radius`, in the node's
    /// own space. Drawn through a filter layer.
    Blur / "blur" => Blur {
        radius: Number = Value::Number(4.0),
    }

    /// Use as mask (Figma's): the node is not drawn; the siblings after it
    /// in its parent are drawn only where it is opaque, by its alpha (its
    /// fill, stroke, opacity and blur). A blurred mask fades what it masks.
    Mask / "mask" => Mask {
        enabled: Bool = Value::Bool(true),
    }

    /// A path (roadmap stage E; plans/specs/svg-import-export.md phase 3):
    /// its outlines, filled together. Packed (plans/specs/packed-paths.md),
    /// they are `d`; expanded, they are `contour` children, and `d` is
    /// empty. Never both. Where outlines overlap, `fill_rule` decides what is
    /// inside, as in SVG: `nonzero` (an outline running the other way cuts a
    /// hole) or `evenodd` (every enclosed outline cuts a hole).
    PathShape / "path" => PathShape {
        fill_rule: Enum = Value::Enum("nonzero".to_owned()) => ["nonzero", "evenodd"],
        d: Geometry = Value::Geometry(crate::geometry::Geometry::empty()),
    }

    /// One outline of a path: its `point` children in sibling order, joined
    /// by lines or curves, closed back to the first or not. Only closed
    /// contours are filled; every contour is stroked.
    Contour / "contour" => Contour { closed: Bool = Value::Bool(false) }

    /// A path point's Bézier handles, relative to the point: `i` leads into
    /// it, `o` out of it. Zero handles make a corner. Leaves on the point,
    /// not child nodes (roadmap §7 item 4), so each can be bound.
    Handles / "handles" => Handles {
        ix: Number = Value::Number(0.0),
        iy: Number = Value::Number(0.0),
        ox: Number = Value::Number(0.0),
        oy: Number = Value::Number(0.0),
    }

    /// Isolated compositing: applied after a shape (fill, stroke, shadow),
    /// or the whole group's children, have been painted.
    Appearance / "appearance" => Appearance {
        opacity: Number = Value::Number(1.0),
    }

    /// Initial two-stop fill. Coordinates are fractions of the local bounds;
    /// radial uses (x0,y0) as centre and the distance to (x1,y1) as radius.
    /// The solid fill remains the fallback when this facet is removed.
    Gradient / "gradient" => Gradient {
        kind: Enum = Value::Enum("linear".to_owned()) => ["linear", "radial"],
        start: Color = Value::Color([0.35, 0.3, 0.95, 1.0]),
        end: Color = Value::Color([1.0, 0.45, 0.65, 1.0]),
        x0: Number = Value::Number(0.0),
        y0: Number = Value::Number(0.0),
        x1: Number = Value::Number(1.0),
        y1: Number = Value::Number(1.0),
    }

    /// A group's local clip frame. Rectangles support a uniform corner
    /// radius; ellipses occupy the same (0,0)-(w,h) frame.
    GroupClip / "group_clip" => GroupClip {
        enabled: Bool = Value::Bool(true),
        shape: Enum = Value::Enum("rect".to_owned()) => ["rect", "ellipse"],
        w: Number = Value::Number(200.0),
        h: Number = Value::Number(200.0),
        radius: Number = Value::Number(0.0),
    }

    /// A group that places its children (plans/specs/layout-and-tables.md
    /// §2.2): `mode` `stack_x`, `stack_y`, `grid`, or `none` (children place
    /// themselves). `gap` separates a stack's items, or a grid's columns;
    /// `row_gap` a grid's rows. `align` places items across a stack or within
    /// a grid cell (`start`, `center`, `end`, `stretch`); `justify` spreads a
    /// stack (`start`, `center`, `end`, `between`). A grid's `columns` and
    /// `rows` are space-separated tracks: `auto`, a length, or `2fr`; rows
    /// left empty are `auto`. `sizing_w`/`sizing_h`: `hug` (the group fits
    /// its content) or `fixed` (its `size`). `contain`: `both` makes it a box
    /// of its own size to its parent's layout, its content laid out inside
    /// it (sized as if empty where it hugs), so what is in it may read its
    /// size (reactive-engine.md §9.2). The positions it gives its children
    /// are published, never stored (`layout.rs`).
    Layout / "layout" => Layout {
        mode: Enum = Value::Enum("stack_y".to_owned()) => ["none", "stack_x", "stack_y", "grid"],
        gap: Number = Value::Number(0.0),
        row_gap: Number = Value::Number(0.0),
        pad_t: Number = Value::Number(0.0),
        pad_r: Number = Value::Number(0.0),
        pad_b: Number = Value::Number(0.0),
        pad_l: Number = Value::Number(0.0),
        align: Enum = Value::Enum("start".to_owned()) => ["start", "center", "end", "stretch"],
        justify: Enum = Value::Enum("start".to_owned()) => ["start", "center", "end", "between"],
        columns: Str = Value::Str(String::new()),
        rows: Str = Value::Str(String::new()),
        sizing_w: Enum = Value::Enum("hug".to_owned()) => ["hug", "fixed"],
        sizing_h: Enum = Value::Enum("hug".to_owned()) => ["hug", "fixed"],
        contain: Enum = Value::Enum("none".to_owned()) => ["none", "both"],
        // CSS min-width, max-width, min-height and max-height, px: 0 sets none.
        min_w: Number = Value::Number(0.0),
        max_w: Number = Value::Number(0.0),
        min_h: Number = Value::Number(0.0),
        max_h: Number = Value::Number(0.0),
    }

    /// How a child sits in its group's layout. `w`/`h`: `auto` (its own
    /// size) or `fill` (what the layout gives it). `align` overrides the
    /// group's (`auto` keeps it). `absolute` takes it out of the layout: it
    /// keeps its own position, as in Figma. In a grid, `column` and `row`
    /// (1-based; 0 flows into the next free cell) and the spans place it.
    LayoutItem / "layout_item" => LayoutItem {
        w: Enum = Value::Enum("auto".to_owned()) => ["auto", "fill"],
        h: Enum = Value::Enum("auto".to_owned()) => ["auto", "fill"],
        align: Enum = Value::Enum("auto".to_owned()) => ["auto", "start", "center", "end", "stretch"],
        absolute: Bool = Value::Bool(false),
        column: Number = Value::Number(0.0),
        row: Number = Value::Number(0.0),
        span_x: Number = Value::Number(1.0),
        span_y: Number = Value::Number(1.0),
    }

    /// Component slot (bitter-lesson `BL-20`): on a `group` inside a
    /// component's template, declares a named slot (default `"default"`) that
    /// receives authored children of each placed `use`; on an authored child
    /// of a `use`, chooses which slot receives it (default `"default"`).
    Slot / "slot" => SlotFacet {
        name: Str = Value::Str("default".to_owned()),
    }

    /// A table (plans/specs/layout-and-tables.md §3): its cells are its
    /// `text` children in reading order, flowing into `columns` (one track
    /// per column, as `layout.columns`: `auto`, a length, `1fr`); a cell's
    /// `layout_item.span_x`/`span_y` merge it with its neighbours. The first
    /// `header` rows are the header. `pad_x`/`pad_y` inset each cell's words
    /// from its edges. `width` 0 hugs the columns; more fixes the table's
    /// width, which `fr` columns share. `header_fill` bands the header,
    /// `zebra_fill` every other body row; transparent for none. `preset`
    /// names the look its cells were styled with (`light`, `boxed`).
    Table / "table" => Table {
        columns: Str = Value::Str("auto auto auto".to_owned()),
        header: Number = Value::Number(1.0),
        pad_x: Number = Value::Number(12.0),
        pad_y: Number = Value::Number(8.0),
        width: Number = Value::Number(0.0),
        header_fill: Color = Value::Color([0.0, 0.0, 0.0, 0.0]),
        zebra_fill: Color = Value::Color([0.0, 0.0, 0.0, 0.0]),
        preset: Enum = Value::Enum("light".to_owned()) => ["light", "boxed"],
    }

    /// A table's lines (layout-and-tables.md §3.2), each a width (0 for
    /// none) and a colour: `outer` around it, `header` under the header
    /// rows, `rows` between body rows, `columns` between columns. Lines are
    /// not drawn through a merged cell.
    Rules / "rules" => Rules {
        outer_width: Number = Value::Number(0.0),
        outer_color: Color = Value::Color([0.0, 0.0, 0.0, 0.2]),
        header_width: Number = Value::Number(1.0),
        header_color: Color = Value::Color([0.0, 0.0, 0.0, 0.2]),
        rows_width: Number = Value::Number(1.0),
        rows_color: Color = Value::Color([0.0, 0.0, 0.0, 0.12]),
        columns_width: Number = Value::Number(0.0),
        columns_color: Color = Value::Color([0.0, 0.0, 0.0, 0.2]),
    }

    /// A text node's words and how its box sizes (plans/specs/text.md §2).
    /// `content` is an ordinary leaf: typed, bound to an expression
    /// (`"P = " + fmt(p, "kPa", 1)`), or driven by a runtime signal.
    /// `sizing` is Figma's: `auto_width` (one line per paragraph, the box
    /// fits it), `auto_height` (wraps at `size.w`, the height fits), or
    /// `fixed` (`size.w` by `size.h`; text may overflow).
    Text / "text" => Text {
        content: Str = Value::Str(String::new()),
        sizing: Enum = Value::Enum("auto_width".to_owned()) => ["auto_width", "auto_height", "fixed"],
        // Styled parts (§2.1): JSON, `[{"start":0,"end":5,"weight":700}]`,
        // byte ranges of `content` and the properties they override.
        runs: Str = Value::Str(String::new()),
        // The point of its box that the text's place is (§9.1): it grows
        // from there. As SVG's `text-anchor` and `dominant-baseline`;
        // `capitals` is the middle of its capital letters.
        anchor: Enum = Value::Enum("start".to_owned()) => ["start", "middle", "end"],
        baseline: Enum = Value::Enum("top".to_owned()) => ["top", "middle", "capitals", "alphabetic", "bottom"],
    }

    /// One style for a whole text node. `line_height` and `letter_spacing`
    /// are percents of `size`, as Figma shows them; a `line_height` of 0
    /// is Auto (the font's own metrics). `tabular` turns on tabular
    /// figures, for readouts whose digits should not jitter. `underline`
    /// and `strike` decorate the whole node; runs may override them.
    Font / "font" => Font {
        family: Str = Value::Str("Inter".to_owned()),
        size: Number = Value::Number(24.0),
        weight: Number = Value::Number(400.0),
        italic: Bool = Value::Bool(false),
        line_height: Number = Value::Number(0.0),
        letter_spacing: Number = Value::Number(0.0),
        align: Enum = Value::Enum("left".to_owned()) => ["left", "center", "right"],
        valign: Enum = Value::Enum("top".to_owned()) => ["top", "middle", "bottom"],
        tabular: Bool = Value::Bool(false),
        underline: Bool = Value::Bool(false),
        strike: Bool = Value::Bool(false),
    }

    Fill / "fill" => Fill {
        color: Color = Value::Color([0.5, 0.5, 0.5, 1.0]),
        opacity: Number = Value::Number(1.0),
    }

    /// How an outline is stroked, as SVG says it: `join` (`round`,
    /// `miter`, `bevel`) with its `miter` limit, `cap` (`round`, `butt`,
    /// `square`), and `dash`, dash and gap lengths separated by spaces
    /// (SVG's `stroke-dasharray`; empty for a solid line), started
    /// `dash_offset` along. Round joins and caps were Iron's only style
    /// before schema 5 and stay the default.
    Stroke / "stroke" => Stroke {
        color: Color = Value::Color([0.0, 0.0, 0.0, 1.0]),
        width: Number = Value::Number(1.0),
        join: Enum = Value::Enum("round".to_owned()) => ["round", "miter", "bevel"],
        cap: Enum = Value::Enum("round".to_owned()) => ["round", "butt", "square"],
        miter: Number = Value::Number(4.0),
        dash: Str = Value::Str(String::new()),
        dash_offset: Number = Value::Number(0.0),
        // SVG's `pathLength`: when positive, `dash` and `dash_offset` are
        // measured as if the path were this long (1 makes them fractions:
        // `dash="1 1"`, `dash_offset="{= 1 - t}"` draws a path on).
        path_length: Number = Value::Number(0.0),
    }

    /// A value a component's state machine moves (plans/specs/machines.md): a
    /// number, a colour, or a text's words. A `channel` child of a definition, copied onto each instance like a
    /// port. `value` is its rest value; while a state differs from it, or a
    /// transition runs, the machine player publishes the instance's value.
    /// Template parts bind to it (`{= #fade.channel.value}`).
    Channel / "channel" => Channel {
        value: Any = Value::Number(0.0),
    }

    /// How a machine is driven from outside, and whether it is moving
    /// (machines.md §10, parents over children). `at`, when 0 or more, is
    /// a position along the machine's states in order (1.5 is half way
    /// from the second to the third): the machine shows that, whatever its
    /// state input says, so a parent's transition can move a child through
    /// its own appear by animating a number. Below 0 (the default) the
    /// machine follows its state input and plays itself. `running` is
    /// published true while one of its transitions is under way.
    Machine / "machine" => Machine {
        at: Number = Value::Number(-1.0),
        running: Bool = Value::Bool(false),
    }

    /// A repeat (plans/specs/repeat.md): a group that draws its children
    /// once per element of `each` (a series), or `count` times when `each`
    /// is not a series, never more than `max`. The group's own children are
    /// the template for one item and are not drawn; the copies are derived
    /// (expand.rs), with ids `#group/~k/local`. Inside the template,
    /// `#group.repeat.item` reads the item and `#group.repeat.index` its
    /// index; each copy reads its own item's (`#group/~k.item.value`). The
    /// template reads item 0. The copies follow `each` and `count` whenever
    /// either changes: an edit, a drag, a published value, the clock.
    ///
    /// `each` is a series or a list (reactivity.md §7). `key`, a function
    /// of an item (`{= item => item.id}`), names each item in its id
    /// (`#group/~B12/local`), so selection, overrides and state follow an
    /// item when the list is reordered or grows at the front. Without one:
    /// a node reference is its own key, a record's `id` field is, else the
    /// value when every value is distinct, else the index.
    ///
    /// `omit` lists keys of items not made (bitter-lesson `BL-14`): a
    /// person's Delete on a copy writes its key here, one undo step, and the
    /// copy stays gone while the list it repeats is remade.
    Repeat / "repeat" => Repeat {
        each: Any = Value::Number(f64::NAN),
        count: Number = Value::Number(0.0),
        max: Number = Value::Number(1000.0),
        key: Any = Value::Number(f64::NAN),
        omit: Any = Value::list(Vec::new()),
        item: Any = Value::Number(0.0),
        index: Number = Value::Number(0.0),
        // Enter and exit (reactivity.md §13, phase 7): an item that joins
        // has `presence` rise 0 to 1 over `enter_ms`; one that leaves is
        // kept, `leaving`, while it falls to 0 over `exit_ms`, then goes.
        // The template reads `presence` and `leaving` as it reads `item`.
        enter_ms: Number = Value::Number(0.0),
        exit_ms: Number = Value::Number(0.0),
        presence: Number = Value::Number(1.0),
        leaving: Bool = Value::Bool(false),
    }

    /// A conditional (reactivity.md §3.1): a group whose children exist
    /// only while `is` is true. They are a template, as a repeat's are; the
    /// one copy, `#group/~on/local`, is derived while the condition holds
    /// and removed when it does not, with whatever session state it held.
    When / "when" => When {
        is: Bool = Value::Bool(true),
        // As a repeat's: the children fade in and out when these are set.
        enter_ms: Number = Value::Number(0.0),
        exit_ms: Number = Value::Number(0.0),
        presence: Number = Value::Number(1.0),
        leaving: Bool = Value::Bool(false),
    }

    /// One item of a repeat (plans/specs/reactivity.md §3.1): on the derived
    /// group `#g/~k` that holds the item's copies. `value` is its element
    /// of `each` (its index, for a `count`) and `index` its position, both
    /// published by the store when structure settles; the copies read them.
    Item / "item" => Item {
        value: Any = Value::Number(0.0),
        index: Number = Value::Number(0.0),
        presence: Number = Value::Number(1.0),
        leaving: Bool = Value::Bool(false),
    }

    /// A named value (plans/specs/repeat.md §7): any value a binding
    /// computes once for others to read as `#n.let.value`, a series, a
    /// number, a function. Never drawn. In a definition's template, each
    /// picture has its own copy, so it may read the picture's box.
    ///
    /// A `let` holding a constant is a **state cell** (reactivity.md §5.1):
    /// actions write it (`on`), and where it is declared decides whose it
    /// is (a picture's, an item's, the document's). `keep` says how long it
    /// lives: `document`, saved and undoable (a write to a copy is an
    /// override on its instance or repeat); `session`, never saved and not
    /// in undo, reset when its scope goes.
    Let / "let" => Let {
        value: Any = Value::Number(f64::NAN),
        keep: Enum = Value::Enum("document".to_owned()) => ["document", "session"],
        provide: Enum = Value::Enum("no".to_owned()) => ["no", "yes", "default"],
        // Values of it that have a name, JSON `{"melting": 1687}`: what a
        // narrative sets it to by that name (narrative-panel.md §10), and how
        // many of its units a second a narrative takes it through (0: any).
        names: Str = Value::Str(String::new()),
        pace: Number = Value::Number(0.0),
    }

    /// What the viewer has selected, for bindings to read (reactivity.md
    /// §2): the store publishes it on every node that carries this facet.
    /// `node` is the first selected node (`ref(#0)`, no node, when nothing
    /// is), `nodes` all of them in pick order, `count` how many. Read a
    /// leaf of the selected node with a tracked read:
    /// `deref(#n.selection.node, 'size.w', 0)`. Session state: the
    /// authored values stay as they are and nothing of it is saved.
    Selection / "selection" => Selection {
        node: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        nodes: Any = Value::Number(f64::NAN),
        count: Number = Value::Number(0.0),
    }

    /// An action (reactivity.md §5.2): writes that run when `event` happens
    /// on its parent, or on something inside it. It listens on its parent
    /// only, so a click finds it in its own root (`EN-18`). The
    /// writes are its own `write` facet and its `set` children, all
    /// computed before any is applied; one firing is one undo step.
    /// `emit` names an event for the host, queued when it fires. `action`
    /// names an action of the code model `model` to call with `args`
    /// (bitter-lesson `BL-5`).
    On / "on" => On {
        event: Enum = Value::Enum("click".to_owned()) => ["click", "press", "release", "enter", "leave", "drag", "wheel"],
        emit: Str = Value::Str(String::new()),
        model: Any = Value::Number(f64::NAN),
        action: Str = Value::Str(String::new()),
        args: Any = Value::Number(f64::NAN),
        // What a `drag` or `wheel` carries, published as it happens: how
        // far the pointer moved since the last event (document px), where
        // it is in the listening node's space, and the wheel (px).
        dx: Number = Value::Number(0.0),
        dy: Number = Value::Number(0.0),
        x: Number = Value::Number(0.0),
        y: Number = Value::Number(0.0),
        delta: Number = Value::Number(0.0),
    }

    /// A value's recent past (step.rs): `of` is what it follows, `delay`
    /// how many seconds it remembers. The store publishes `out`, the value
    /// as it was `delay` seconds ago; `dash`, where the value was on along
    /// a path of length 1 (a `stroke.dash` for `stroke.path_length="1"`),
    /// newest at the path's start; `ages` and `values`, the changes still
    /// remembered, newest first; `profile`, the value along that path at
    /// evenly spaced points (`step::PROFILE_SAMPLES`), newest first, for a
    /// shape drawn along it (`along`). Session state on presentation time.
    Trace / "trace" => Trace {
        of: Any = Value::Number(0.0),
        delay: Number = Value::Number(1.0),
        out: Any = Value::Number(0.0),
        dash: Str = Value::Str("0 1".to_owned()),
        ages: Any = Value::Number(f64::NAN),
        values: Any = Value::Number(f64::NAN),
        profile: Any = Value::Number(f64::NAN),
    }

    /// A question to a Model (query.rs): `model` names it (to the host, a
    /// URL), `input` is what it is asked (usually a `record(…)`), and
    /// `debounce` how many seconds the input must rest before asking
    /// again. The store publishes `status`, `value` (`initial` until the
    /// first answer), `error`, and `stale`: the value answers older
    /// input. Asked only while something reads it.
    ///
    /// A code model (`model` `code:js`) carries its program in `source`:
    /// the host runs it in a sandbox on `input`, and its answer's `scene`
    /// is drawn by the scene group that reads it (`code_model` nodes).
    Query / "query" => Query {
        model: Str = Value::Str(String::new()),
        source: Str = Value::Str(String::new()),
        input: Any = Value::Number(f64::NAN),
        debounce: Number = Value::Number(0.2),
        initial: Any = Value::Number(f64::NAN),
        status: Enum = Value::Enum("idle".to_owned()) => ["idle", "pending", "ready", "error"],
        value: Any = Value::Number(f64::NAN),
        error: Str = Value::Str(String::new()),
        stale: Bool = Value::Bool(false),
        size: Any = Value::Number(f64::NAN),
    }

    /// A value its own formula advances once a frame (step.rs): `next`
    /// reads `value` and `dt` (the seconds the last step took) and gives
    /// the next value; `reset` puts it back to `initial`. The store
    /// publishes `value` and `dt`. Session state on presentation time.
    Accumulate / "accumulate" => Accumulate {
        initial: Any = Value::Number(0.0),
        next: Any = Value::Number(f64::NAN),
        reset: Bool = Value::Bool(false),
        value: Any = Value::Number(0.0),
        dt: Number = Value::Number(0.0),
    }

    /// One write of an action: `target`'s leaf `prop` (a `let`'s value,
    /// unless said) becomes `to`; or, with `verb` `toggle`, its opposite;
    /// with `step`, itself plus `by`.
    Write / "write" => Write {
        target: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        prop: Str = Value::Str("let.value".to_owned()),
        verb: Enum = Value::Enum("set".to_owned()) => ["set", "toggle", "step"],
        to: Any = Value::Number(f64::NAN),
        by: Number = Value::Number(1.0),
    }

    /// A transition between two states of a machine: `from` and `to` (state
    /// names, `*` for any), its length and its easing (a curve name or
    /// `cubic-bezier(…)`). Channels without a tween ease over all of it.
    Transition / "transition" => Transition {
        from: Str = Value::Str("*".to_owned()),
        to: Str = Value::Str("*".to_owned()),
        ms: Number = Value::Number(300.0),
        ease: Str = Value::Str("easy_ease".to_owned()),
    }

    /// One channel's motion inside a transition, as fractions of it: from
    /// `start` to `end` (0..1 of the transition's progress), shaped by
    /// `ease` (empty: the transition's own); so retiming the transition
    /// keeps its proportions. The same
    /// as `ease(curve, window(progress, start, end))`. `shape`, when bound
    /// to a function of progress (`{= p => …}`), replaces all three: any
    /// motion, an overshoot or a pulse (machines.md §9 Q7).
    Tween / "tween" => Tween {
        channel: Str = Value::Str(String::new()),
        start: Number = Value::Number(0.0),
        end: Number = Value::Number(1.0),
        ease: Str = Value::Str(String::new()),
        shape: Any = Value::Number(f64::NAN),
    }

    /// A machine state patch (variation.rs): the states it applies in,
    /// `*` or names separated by spaces. Its args are the channel values
    /// it sets there.
    Patch / "patch" => Patch {
        states: Str = Value::Str(String::new()),
    }

    /// A colour token (palette.rs): its value in the light and the dark
    /// theme; `color` is the one in use, published by the store.
    Token / "token" => Token {
        light: Color = Value::Color([0.0, 0.0, 0.0, 1.0]),
        dark: Color = Value::Color([1.0, 1.0, 1.0, 1.0]),
        color: Color = Value::Color([0.0, 0.0, 0.0, 1.0]),
    }

    /// Figma's constraints (plans/specs/frame-constraints.md): how a part of
    /// a resizable component's picture follows the picture's box when it is
    /// resized, measured at the template's own size. `left` (and `top`)
    /// stays put; `right` keeps its distance to the right edge;
    /// `left_right` stretches with the box; `center` keeps its offset from
    /// the centre; `scale` moves and stretches in proportion. Published by
    /// the layout step on each instance's copy, never stored.
    Constraints / "constraints" => Constraints {
        horizontal: Enum = Value::Enum("left".to_owned()) => ["left", "right", "left_right", "center", "scale"],
        vertical: Enum = Value::Enum("top".to_owned()) => ["top", "bottom", "top_bottom", "center", "scale"],
    }

    /// After Effects' Trim Paths (plans/specs/wires-and-formulas.md §5): the
    /// part of a shape's outline that is stroked, as fractions of its length,
    /// `start` to `end`, shifted by `offset` (wrapping). The fill is whole.
    /// "Draw this line on" is `trim.end` going from 0 to 1. `mode`: a path
    /// of several pieces trims each at once (`simultaneously`) or as one
    /// line, piece after piece (`individually`).
    Trim / "trim" => Trim {
        start: Number = Value::Number(0.0),
        end: Number = Value::Number(1.0),
        offset: Number = Value::Number(0.0),
        mode: Enum = Value::Enum("simultaneously".to_owned()) => ["simultaneously", "individually"],
    }

    /// Which mesh asset a `mesh` node shows, and how its surface looks:
    /// matte, glass (smooth, reflective, see-through; bitter-lesson BL-6) or
    /// unlit. `roughness` and `metallic` (0..1, clamped) tune a lit look's
    /// surface; NaN keeps the look's own (matte 0.6, glass 0.06; metallic 0).
    /// When `asset` is `"image"`, `image` is a typed reference to the
    /// content-addressed PNG (its lowercase SHA-256 hex digest), `image_width` and `image_height` hold its
    /// pixel dimensions, and `crop_left`/`crop_top`/`crop_right`/`crop_bottom`
    /// hold its normalised top-left crop bounds (`0..1`).
    Mesh / "mesh" => Mesh {
        asset: Str = Value::Str("torus".to_owned()),
        geometry: Any = Value::Number(f64::NAN),
        image: Asset = Value::Asset(crate::value::AssetRef::none()),
        image_width: Number = Value::Number(0.0),
        image_height: Number = Value::Number(0.0),
        crop_left: Number = Value::Number(0.0),
        crop_top: Number = Value::Number(0.0),
        crop_right: Number = Value::Number(1.0),
        crop_bottom: Number = Value::Number(1.0),
        cast_shadow: Bool = Value::Bool(true),
        look: Enum = Value::Enum("matte".to_owned()) => ["matte", "glass", "unlit"],
        roughness: Number = Value::Number(f64::NAN),
        metallic: Number = Value::Number(f64::NAN),
    }

    /// A `line3`'s points, x, y, z interleaved, in its own space; a NaN
    /// point breaks the line (bitter-lesson BL-6).
    Line3 / "line3" => Line3 { points: Any = Value::Number(f64::NAN) }

    /// A `raster`'s cells (bitter-lesson BL-6): `values`, `cols`×`rows` of
    /// them row by row, coloured by `palette` (colours spread evenly from
    /// `lo` to `hi`) or else `colormap`; `lo` and `hi` default to the
    /// values' range. A NaN cell is clear.
    Raster / "raster" => Raster {
        cols: Number = Value::Number(1.0),
        rows: Number = Value::Number(1.0),
        values: Any = Value::Number(f64::NAN),
        colormap: Enum = Value::Enum("viridis".to_owned()) => ["viridis", "magma", "gray", "rdbu"],
        palette: Any = Value::Number(f64::NAN),
        lo: Number = Value::Number(f64::NAN),
        hi: Number = Value::Number(f64::NAN),
    }

    /// A scalar-on-a-track control (doc 02 §9.3). `value` is the leaf other
    /// properties will bind to.
    Slider / "slider" => Slider {
        min: Number = Value::Number(0.0),
        max: Number = Value::Number(1.0),
        step: Number = Value::Number(0.01),
        value: Number = Value::Number(0.5),
        color: Color = Slot::bound(crate::expr::Expr::parse("@accent").expect("built-in token")),
        track_color: Color = Slot::bound(crate::expr::Expr::parse("@slider-track").expect("built-in token")),
        thumb_color: Color = Slot::bound(crate::expr::Expr::parse("@slider-thumb").expect("built-in token")),
    }

    /// Scripted time (doc 05 §2): where a clip's keys are measured from, on
    /// the clock. Its length is its keys' (timeline.md §12.1).
    Timing / "timing" => Timing {
        start: Number = Value::Number(0.0),
    }

    /// What a clip animates: one property of its targets (`animates`
    /// relations, doc 05 §3), through its `key` children.
    Clip / "clip" => Clip {
        prop: Str = Value::Str(String::new()),
    }

    /// One keyframe of a clip (timeline.md §12.1): `t` seconds after the
    /// clip's start, `value` (the target leaf's kind), and the easing into
    /// the next key (`hold` keeps this value until it).
    Key / "key" => Key {
        t: Number = Value::Number(0.0),
        value: Any = Value::Number(0.0),
        easing: Enum = Value::Enum("linear".to_owned()) => ["linear", "ease_in", "ease_out", "ease_in_out", "ease", "easy_ease", "hold"],
        // On a key that changes a component's state (machines.md §4.2): how
        // long this occurrence of the transition takes, in seconds; `auto`
        // (NaN), the transition's own length. Retimes one occurrence.
        span: Number = Value::Number(f64::NAN),
    }

    /// A page's playhead (timeline.md §4.1, `EN-20`): the time `page`'s
    /// clips are sampled at, and whether it advances with wall time, at
    /// `rate`, looping between `loop_in` and `loop_out` (equal: no loop),
    /// while the page runs (shown, or run mode always). A session node's,
    /// so scrubbing is never saved and never undone.
    Clock / "clock" => Clock {
        page: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        t: Number = Value::Number(0.0),
        playing: Bool = Value::Bool(false),
        // Auto-keyframe (timeline.md §12.2): a drag on an animated leaf adds
        // or sets a key at `t`; on an unanimated one, starts an animation.
        autokey: Bool = Value::Bool(false),
        rate: Number = Value::Number(1.0),
        loop_in: Number = Value::Number(0.0),
        loop_out: Number = Value::Number(0.0),
    }

    /// How a projection is being looked at along one axis (timeline.md
    /// §4.2): `t0` at the left edge, `pps` units per second (pixels per
    /// unit), `label_w` the header column's width, `y0` how far its rows
    /// are scrolled up under the ruler (px). A drag holds these fixed: it
    /// edits what a view shows, never how it is looked at. `cursor` is the
    /// playhead's time when the view has a time of its own (inside a
    /// transition, how far into it, s): what the view shows, so it moves.
    Axis / "axis" => Axis {
        t0: Number = Value::Number(0.0),
        pps: Number = Value::Number(100.0),
        label_w: Number = Value::Number(160.0),
        y0: Number = Value::Number(0.0),
        cursor: Number = Value::Number(0.0),
    }

    /// A value laid along a node (timeline.md §7): with `affords.drag=
    /// "track"`, the pointer at local `x` (along `affords.axis`) means
    /// `origin + x · scale`, so a press jumps `value` there and a drag
    /// scrubs it, as a slider's does. `value` is usually bound, and moves its
    /// source: a timeline's ruler is a track whose value is the clock's `t`.
    Track / "track" => Track {
        value: Number = Value::Number(0.0),
        origin: Number = Value::Number(0.0),
        scale: Number = Value::Number(1.0),
        // The range a press or drag keeps `value` in: never below `min`,
        // and never above `max` unless `max` ≤ `min` (no upper end).
        min: Number = Value::Number(0.0),
        max: Number = Value::Number(0.0),
    }

    /// A narrative's line of steps (steps-in-the-document.md §1): what its words link to. Several can speak of one.
    Narrative / "narrative" => Narrative { line: Ref = Value::Ref(crate::id::NodeId::from_raw(0)) }

    /// One step of a line (steps-in-the-document.md §1). `page`: the page it goes to, which the steps after it are about too; what such a step
    /// sets is so at once. `focus`: ids of what it brings into sight.
    Step / "step" => Step {
        page: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        focus: Str = Value::Str(String::new()),
    }

    /// What a step changes: `prop` (`transform2d.x`; of a page, `time`) of `of` becomes `value`: one of its kind, or a name it has for one; for a
    /// time also a clip, to whose end. It is done with its step, or with the step `over`; in the step `until` it goes back.
    Change / "change" => Change {
        of: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        prop: Str = Value::Str(String::new()),
        value: Any = Value::Number(0.0),
        over: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        until: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
    }

    /// One block of a narrative (narrative-panel.md §7.1): a paragraph, a
    /// heading of `level`, a list item, a quote, code, or a view block, which
    /// links to the `step` that goes to its page.
    Block / "block" => Block {
        kind: Enum = Value::Enum("paragraph".to_owned()) => ["paragraph", "heading", "bullet", "ordered", "quote", "code", "view"],
        level: Number = Value::Number(1.0),
        step: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
    }

    /// A block's words and their marks (narrative-panel.md §7.1). `marks`
    /// is JSON, `[{"type":"mention","start":0,"end":5,"target":"#4"}]`,
    /// offsets in UTF-16 code units of `text`: `mention` (a node), `value`
    /// (an atom over one U+FFFC; `target` a leaf, `fmt` optional), `strong`,
    /// `em`, `code`, `link` (`href`), `go` (`target`: the step they tell).
    RichText / "richtext" => RichText {
        text: Str = Value::Str(String::new()),
        marks: Str = Value::Str(String::new()),
    }

    /// A geometric relationship with no direction (constraint-system.md §4.1).
    /// Operands are `constrains` relations. `value` is a distance or angle
    /// for the kinds that use one, and may be bound: a driving dimension.
    Constraint / "constraint" => Constraint {
        kind: Enum = Value::Enum("coincident".to_owned()) => ["coincident", "distance", "pin", "fix", "angle", "horizontal", "vertical", "mate"],
        value: Number = Value::Number(0.0),
        enabled: Bool = Value::Bool(true),
    }

    /// Which definition an `entity` instantiates (ECM §4.3), and how
    /// (component-model.md §5.2): `linked`, its ports and pictures expanded
    /// from the definition and never stored; or `detached`, plain authored
    /// nodes that only remember where they came from.
    Instance / "instance" => Instance {
        def: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        mode: Enum = Value::Enum("linked".to_owned()) => ["linked", "detached", "main"],
    }

    /// A per-instance change to one leaf of what an instance derives
    /// (component-model.md §5.3): `target` is the definition node, `leaf`
    /// the path in it (`fill.color`), `value` the constant that replaces the
    /// definition's. An `override` node is a child of the instance (its
    /// entity, or a `use`); expansion applies it after copying the template.
    Override / "override" => Override {
        target: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        leaf: Str = Value::Str(String::new()),
        value: Any = Value::Number(0.0),
    }

    /// Where a port sits on a picture (component-model.md, anchors): an
    /// `empty` carrying this marks `port`. `wx`, `wy` are its position in its
    /// composition, derived by the graph from its ancestors' transforms
    /// (`anchor.rs`); readers bind to them. A `follow` anchor is placed at
    /// the anchor of whatever its port is connected to, in the same
    /// composition: a fiber's ends follow what they plug into.
    Anchor / "anchor" => Anchor {
        port: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        follow: Bool = Value::Bool(false),
        wx: Number = Value::Number(0.0),
        wy: Number = Value::Number(0.0),
        wrot: Number = Value::Number(0.0),
    }

    /// A path point controlled by an empty without changing contour ownership.
    /// Offsets are in the control's local frame. Position bindings use these
    /// leaves; tangents remain authored in the path's frame.
    Attachment / "attachment" => Attachment {
        control: Ref = Value::Ref(crate::id::NodeId::from_raw(0)),
        dx: Number = Value::Number(0.0),
        dy: Number = Value::Number(0.0),
    }

    /// A placed picture of a component in one composition
    /// (component-model.md §5.1): a `use` node figures its entity, and its
    /// children are the definition's template for `notation`, expanded.
    Use / "use" => Use { notation: Str = Value::Str("free".to_owned()) }

    /// A definition's template for one notation (ECM §4.2). Its children are
    /// the subtree an instance copies; their bindings may read the
    /// definition's `port_spec`s (`#spec.port.signal`), which instantiation
    /// rewrites to the instance's ports.
    Template / "template" => Template {
        notation: Str = Value::Str("free".to_owned()),
        dims: Enum = Value::Enum("2d".to_owned()) => ["2d", "3d"],
    }

    /// Where a definition came from (component-model.md §10,
    /// component-authoring.md §6): `std:<key>` for the app's standard
    /// components, copied in on first use.
    Import / "import" => Import { source: Str = Value::Str(String::new()), version: Str = Value::Str(String::new()) }

    /// A composition shown inside another (ECM §7.4): a live reference, not a
    /// copy. 2D in 2D or 3D in 3D places and clips it like a group; 3D in 2D
    /// is a camera view; 2D in 3D a plane.
    Embed / "embed" => Embed { source: Ref = Value::Ref(crate::id::NodeId::from_raw(0)) }

    /// Which camera of the embedded 3D composition the embed looks through.
    /// Absent: a derived default view framing all of its content.
    EmbedCamera / "embed_camera" => EmbedCamera { camera: Ref = Value::Ref(crate::id::NodeId::from_raw(0)) }

    /// Where a 3D embed's derived view looks from (bitter-lesson BL-6): a
    /// turn about the content's centre (`yaw`, radians about up), a tilt
    /// above it (`pitch`), and `zoom` (2 is twice as close). NaN: the
    /// default direction. Written by orbiting the entered embed, one undo
    /// step a drag; leaves others may bind to share the view.
    Orbit / "orbit" => Orbit {
        yaw: Number = Value::Number(f64::NAN),
        pitch: Number = Value::Number(f64::NAN),
        zoom: Number = Value::Number(1.0),
    }

    /// A manual bounding box for an embed, in the embedded composition's own
    /// space, as corners (names no other facet uses, so a bare `x` on
    /// an embed still means its position). Absent: the bounds of everything
    /// inside.
    Frame / "frame" => Frame {
        x0: Number = Value::Number(0.0),
        y0: Number = Value::Number(0.0),
        x1: Number = Value::Number(400.0),
        y1: Number = Value::Number(300.0),
    }

    /// Sun and spot shine along local -Z. Cone is the outer half-angle in radians.
    Light / "light" => Light {
        kind: Enum = Value::Enum("sun".to_owned()) => ["sun", "point", "spot"],
        color: Color = Value::Color([1.0; 4]),
        intensity: Number = Value::Number(1.0),
        range: Number = Value::Number(10.0),
        cone: Number = Value::Number(0.6),
        shadow: Bool = Value::Bool(false),
        visible: Bool = Value::Bool(true),
    }

    /// A camera in a 3D composition (ECM §7.4). `fov` is vertical, in
    /// radians; `aspect` (width / height) sets the shape of an embed that
    /// looks through it.
    Camera / "camera" => Camera {
        fov: Number = Value::Number(0.8),
        aspect: Number = Value::Number(1.5),
        near: Number = Value::Number(0.1),
        far: Number = Value::Number(1000.0),
    }

    /// A port on an entity, or a definition's spec for one (ECM §6.1). `kind`
    /// names a port kind (`port::KINDS`), which declares its variables: a
    /// one-way `signal`, or an `across`/`through` pair. An out-port's signal
    /// is the definition's behaviour, a binding; an in-port's is its
    /// connection partner's, derived by the graph, never stored.
    Port / "port" => Port {
        kind: Str = Value::Str("value".to_owned()),
        dir: Enum = Value::Enum("in".to_owned()) => ["in", "out"],
        signal: Any = Value::Number(0.0),
        across: Any = Value::Number(0.0),
        through: Any = Value::Number(0.0),
        // What plugs into it (component-authoring.md §4): a connector type
        // ("" matches any) and a gender (`any`, `male`, `female`, `neutral`).
        connector: Str = Value::Str(String::new()),
        gender: Enum = Value::Enum("any".to_owned()) => ["any", "male", "female", "neutral"],
        // What it carries (plans/specs/types-and-units.md): `nm`,
        // `choice(hidden|shown)`, `like(xs) | auto`…; empty is loose.
        datatype: Str = Value::Str(String::new()),
        // Whether it shows as a pin on the component's edge (§6): `auto`
        // (when connected, bound or changed), `pin` (always), `settings`
        // (only in the inspector); and the group it folds into.
        show: Enum = Value::Enum("auto".to_owned()) => ["auto", "pin", "settings"],
        group: Str = Value::Str(String::new()),
        // As a `let`'s.
        names: Str = Value::Str(String::new()),
        pace: Number = Value::Number(0.0),
    }

    /// A behaviour equation of a definition or entity (ECM §6.1): `lhs` and
    /// `rhs` are expressions over its ports' across and through values and
    /// its parameters, solved with the connections' equations, never in a
    /// fixed direction.
    Equation / "equation" => Equation {
        lhs: Any = Value::Number(0.0),
        rhs: Any = Value::Number(0.0),
    }

    /// A connection between two ports (ECM §6): its ends are two `connects`
    /// relations. `domain` is informational; the ports' kinds decide.
    Connection / "connection" => Connection { domain: Str = Value::Str(String::new()) }

    /// A node's own behaviour, the inline exception to its contexts
    /// (affordances.md §4.4): `style` is CSS-like, `drag: ring; drives:
    /// transform2d.rot`, a bare field meaning the `affords` domain; `scope`
    /// says whether it is for the node itself or for its children.
    Affords / "affords" => Affords {
        style: Str = Value::Str(String::new()),
        scope: Enum = Value::Enum("self".to_owned()) => ["self", "children"],
    }

    /// The context a container carries for its children and itself, by name
    /// (affordances.md §4.3): a document context (or a built-in one) in place
    /// of the one its type would carry.
    ContextOf / "context" => ContextOf { name: Str = Value::Str(String::new()) }

    /// A node's interaction state, readable by its bindings (affordances.md
    /// §8.1): the host publishes it while the node is hovered, selected,
    /// pressed or dragged; the authored values stay `false`, and nothing of
    /// it is saved but the facet. A binding reading it may drive only how a
    /// node looks (appearance, fill, gradient, stroke, shadow), so hovering
    /// never edits the document. Opt-in: a node without it has no state to
    /// read, and costs nothing.
    Interaction / "interaction" => Interaction {
        hovered: Bool = Value::Bool(false),
        selected: Bool = Value::Bool(false),
        pressed: Bool = Value::Bool(false),
        dragged: Bool = Value::Bool(false),
    }

    /// A document's own context (plans/specs/contexts.md §2.2), in the
    /// markup the built-in ones are written in: `<context name="…">` holding
    /// `<rule …/>`s. One whose name is a built-in context's (`std:table`)
    /// adds its rules after the built-in's, overriding it in this document.
    ContextDef / "context_def" => ContextDef { markup: Str = Value::Str(String::new()) }

    /// A composition root (ECM §5): one diagram in one notation, 2D or 3D.
    /// Its subtree is layout, figures and composition-local geometry.
    /// `run` is when its views render (free-running.md §2): `auto` (when
    /// it or anything it shows is live), `always`, or `on_demand`.
    Composition / "composition" => Composition {
        notation: Str = Value::Str("free".to_owned()),
        dims: Enum = Value::Enum("2d".to_owned()) => ["2d", "3d"],
        run: Enum = Value::Enum("auto".to_owned()) => ["auto", "always", "on_demand"],
        // Editor canvas appearance, shared by views of this composition.
        background: Enum = Value::Enum("theme".to_owned()) => ["theme", "custom"],
        background_color: Color = Value::Color([1.0, 1.0, 1.0, 1.0]),
        grid: Enum = Value::Enum("off".to_owned()) => ["off", "lines", "dots"],
        ground: Enum = Value::Enum("none".to_owned()) => ["none", "shadow"],
        grid_spacing: Number = Value::Number(20.0),
        // Moving, resizing and drawing shapes snap to the shown grid's
        // points (document px, `grid_spacing` apart).
        grid_snap: Bool = Value::Bool(true),
        // The grid marks' opacity, 0 to 1, over the background.
        grid_opacity: Number = Value::Number(0.15),
    }

    @dynamic {
        /// An instance's arguments: one slot per `in` port its definition
        /// declares (component-model.md §4), each a constant or a binding in
        /// the parent scope. The instance's `in` port reads its argument
        /// unless a connection feeds it. Fields are validated against the
        /// definition at apply time, not here.
        Args / "args" => Args
    }
}

/// The run-time facet: a map from interned argument name to slot.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Args {
    pub slots: BTreeMap<&'static str, Slot>,
}

impl Args {
    pub fn field_names(&self) -> Vec<&'static str> {
        self.slots.keys().copied().collect()
    }

    /// Add or replace an argument.
    pub fn insert(&mut self, name: &str, slot: Slot) {
        self.slots.insert(intern(name), slot);
    }
}

impl LeafStruct for Args {
    const KIND: FacetKind = FacetKind::Args;
    const FIELDS: &'static [(&'static str, ValueKind)] = &[];
    const OPTIONS: &'static [(&'static str, &'static [&'static str])] = &[];
    fn get(&self, field: &str) -> Option<&Slot> {
        self.slots.get(field)
    }
    fn get_mut(&mut self, field: &str) -> Option<&mut Slot> {
        self.slots.get_mut(field)
    }
    fn wrap(self) -> Facet {
        Facet::Args(Box::new(self))
    }
    fn unwrap_ref(c: &Facet) -> Option<&Self> {
        match c {
            Facet::Args(v) => Some(&**v),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeafError {
    UnknownFacet(String),
    UnknownField {
        facet: FacetKind,
        field: String,
    },
    TypeMismatch {
        path: LeafPath,
        expected: ValueKind,
        got: ValueKind,
    },
    /// A binding on a leaf no expression can produce.
    ConstantOnly(LeafPath),
    /// A value of the right kind's text that does not parse (path data).
    BadValue { path: LeafPath, message: String },
}

impl fmt::Display for LeafError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LeafError::UnknownFacet(c) => write!(f, "unknown component {c:?}"),
            LeafError::ConstantOnly(path) => write!(f, "{path} holds a constant; it cannot be bound"),
            LeafError::BadValue { path, message } => write!(f, "{path}: {message}"),
            LeafError::UnknownField { facet, field } => {
                if facet.is_dynamic() {
                    return write!(f, "{} has no argument {:?} (arguments come from the definition's in ports)", facet.name(), field);
                }
                let available: Vec<&str> = facet.fields().iter().map(|(n, _)| *n).collect();
                write!(
                    f,
                    "component {:?} has no field {:?}; available: {}",
                    facet.name(),
                    field,
                    available.join(", ")
                )
            }
            LeafError::TypeMismatch {
                path,
                expected,
                got,
            } => {
                write!(
                    f,
                    "{path} expects {} but got {}",
                    expected.name(),
                    got.name()
                )
            }
        }
    }
}
impl std::error::Error for LeafError {}

impl Facet {
    /// The compile-time fields; empty for `args`. Prefer
    /// [`Facet::field_names`] to enumerate an instance's leaves.
    pub fn fields(&self) -> &'static [(&'static str, ValueKind)] {
        self.kind().fields()
    }

    /// The declared kind of a field this instance has: the table's for a
    /// static facet, `Any` for an argument (the definition decides).
    pub fn field_kind(&self, field: &str) -> Option<ValueKind> {
        if self.kind().is_dynamic() {
            return self.get(field).map(|_| ValueKind::Any);
        }
        self.kind().fields().iter().find(|(n, _)| *n == field).map(|(_, k)| *k)
    }

    /// Replace one field's slot, checking the value kind. Returns the previous
    /// slot, which is what an inverse op needs. An argument must already
    /// exist: arguments are created with the facet (so an inverse is
    /// always a `Set` back), and validated against the definition by the
    /// applier.
    pub fn set(&mut self, field: &str, slot: Slot) -> Result<Slot, LeafError> {
        let kind = self.kind();
        let expected = self.field_kind(field).ok_or_else(|| LeafError::UnknownField {
            facet: kind,
            field: field.to_owned(),
        })?;
        // A path's outlines may be written as SVG path data, constant or
        // bound (plans/specs/plot.md §2): text becomes geometry here, and a
        // binding's text in the graph.
        let slot = match slot {
            Slot::Const(Value::Str(text)) if expected == ValueKind::Geometry => {
                let g = crate::geometry::Geometry::from_svg_path(&text).map_err(|message| LeafError::BadValue { path: LeafPath::new(kind, field).expect("field checked above"), message })?;
                Slot::Const(Value::Geometry(std::sync::Arc::new(g)))
            }
            // A port's declared type must parse.
            Slot::Const(Value::Str(text)) if kind == FacetKind::Port && field == "datatype" => {
                crate::types::Type::parse(&text).map_err(|message| LeafError::BadValue { path: LeafPath::new(kind, field).expect("field checked above"), message })?;
                Slot::Const(Value::Str(text))
            }
            slot => slot,
        };
        // A binding's kind is only known when it is evaluated; the graph
        // reports a mismatch then. Constants are checked here.
        if let Some(v) = slot.constant()
            && expected != ValueKind::Any
            && v.kind() != expected
        {
            let path = LeafPath::new(kind, field).expect("field checked above");
            return Err(LeafError::TypeMismatch {
                path,
                expected,
                got: v.kind(),
            });
        }
        let target = self.get_mut(field).expect("field checked above");
        Ok(std::mem::replace(target, slot))
    }

    /// Object of `field: slot`, the file and op shape.
    pub fn to_json(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        for name in self.field_names() {
            let slot = self.get(name).expect("declared field");
            m.insert(name.to_owned(), serde_json::to_value(slot).expect("slot serialises"));
        }
        serde_json::Value::Object(m)
    }

    /// Inverse of [`Facet::to_json`]. Missing fields take defaults;
    /// unknown fields are an error rather than silently dropped. An `args`
    /// object defines its fields.
    pub fn from_json(kind: FacetKind, v: &serde_json::Value) -> Result<Facet, String> {
        let obj = v
            .as_object()
            .ok_or_else(|| format!("component {:?} must be an object", kind.name()))?;
        let mut c = kind.default_facet();
        for (field, raw) in obj {
            // Through `Slot`, not `Value`, so `{"bind": …}` becomes a binding.
            let slot: Slot = serde_json::from_value(raw.clone())
                .map_err(|e| format!("{}.{field}: {e}", kind.name()))?;
            match &mut c {
                Facet::Args(p) => p.insert(field, slot),
                _ => {
                    c.set(field, slot).map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(c)
    }
}

impl Serialize for FacetKind {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for FacetKind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        FacetKind::from_name(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown component kind {s:?}")))
    }
}

/// A facet in an op serialises as `{"<kind>": {fields}}`.
impl Serialize for Facet {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(1))?;
        m.serialize_entry(self.kind().name(), &self.to_json())?;
        m.end()
    }
}

impl<'de> Deserialize<'de> for Facet {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(d)?;
        let obj = raw
            .as_object()
            .filter(|o| o.len() == 1)
            .ok_or_else(|| serde::de::Error::custom("component must be a single-key object"))?;
        let (k, v) = obj.iter().next().expect("len 1");
        let kind = FacetKind::from_name(k)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown component kind {k:?}")))?;
        Facet::from_json(kind, v).map_err(serde::de::Error::custom)
    }
}

/// `facet.field`, the address of one editable value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LeafPath {
    pub facet: FacetKind,
    pub field: &'static str,
}

impl LeafPath {
    /// Whether structure reads this field (which template a picture expands):
    /// read as its constant until EN-5 makes a binding on it take effect, and a
    /// binding on it is reported, not ignored (engine.md E3).
    pub fn is_structural(&self) -> bool {
        matches!((self.facet, self.field), (FacetKind::Use | FacetKind::Template, "notation") | (FacetKind::Template | FacetKind::Composition, "dims") | (FacetKind::Embed, "source"))
    }

    /// A path into a declared field, or into any argument of a dynamic
    /// facet (whether a node has that parameter is checked at use).
    pub fn new(facet: FacetKind, field: &str) -> Result<LeafPath, LeafError> {
        if facet.is_dynamic() {
            if field.is_empty() {
                return Err(LeafError::UnknownField { facet, field: field.to_owned() });
            }
            return Ok(LeafPath { facet, field: intern(field) });
        }
        facet
            .fields()
            .iter()
            .find(|(n, _)| *n == field)
            .map(|(n, _)| LeafPath {
                facet,
                field: n,
            })
            .ok_or_else(|| LeafError::UnknownField {
                facet,
                field: field.to_owned(),
            })
    }

    /// The declared kind; `Any` for a parameter.
    pub fn kind(&self) -> ValueKind {
        if self.facet.is_dynamic() {
            return ValueKind::Any;
        }
        self.facet
            .fields()
            .iter()
            .find(|(n, _)| *n == self.field)
            .map(|(_, k)| *k)
            .expect("constructed from a declared field")
    }
}

impl FromStr for LeafPath {
    type Err = LeafError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (c, f) = s
            .split_once('.')
            .ok_or_else(|| LeafError::UnknownFacet(s.to_owned()))?;
        let facet =
            FacetKind::from_name(c).ok_or_else(|| LeafError::UnknownFacet(c.to_owned()))?;
        LeafPath::new(facet, f)
    }
}

impl fmt::Display for LeafPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.facet.name(), self.field)
    }
}

impl fmt::Debug for LeafPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Serialize for LeafPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for LeafPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_checks_kind_and_returns_old() {
        let mut t = Transform2d::default().wrap();
        let old = t.set("x", Slot::Const(Value::Number(4.0))).unwrap();
        assert_eq!(old, Slot::Const(Value::Number(0.0)));
        assert_eq!(t.get("x"), Some(&Slot::Const(Value::Number(4.0))));
        let err = t.set("x", Slot::Const(Value::Bool(true))).unwrap_err();
        assert!(matches!(err, LeafError::TypeMismatch { .. }));
        assert!(matches!(
            t.set("nope", Slot::Const(Value::Number(1.0))),
            Err(LeafError::UnknownField { .. })
        ));
    }

    #[test]
    fn json_roundtrip() {
        let mut f = Fill::default().wrap();
        f.set("opacity", Value::Number(0.25).into()).unwrap();
        let j = serde_json::to_string(&f).unwrap();
        assert_eq!(
            j,
            r#"{"fill":{"color":{"rgba":[0.5,0.5,0.5,1.0]},"opacity":0.25}}"#
        );
        let back: Facet = serde_json::from_str(&j).unwrap();
        assert_eq!(back, f);
        assert!(
            Facet::from_json(FacetKind::Fill, &serde_json::json!({"nope": 1})).is_err()
        );
    }

    #[test]
    fn leaf_path_parses() {
        let p: LeafPath = "transform2d.x".parse().unwrap();
        assert_eq!(p.facet, FacetKind::Transform2d);
        assert_eq!(p.kind(), ValueKind::Number);
        assert_eq!(p.to_string(), "transform2d.x");
        assert!("transform2d.q".parse::<LeafPath>().is_err());
        assert!("nope.x".parse::<LeafPath>().is_err());
        assert!("x".parse::<LeafPath>().is_err());
        // Arguments are run-time fields: any name is a path, kind Any.
        let p: LeafPath = "args.waist".parse().unwrap();
        assert_eq!((p.facet, p.field, p.kind()), (FacetKind::Args, "waist", ValueKind::Any));
        assert_eq!(p, LeafPath::new(FacetKind::Args, &String::from("waist")).unwrap());
        assert!("args.".parse::<LeafPath>().is_err());
    }

    #[test]
    fn args_are_a_dynamic_facet() {
        let mut p = Args::default();
        p.insert("level", Slot::Const(Value::Number(0.4)));
        p.insert("power", Slot::Const(Value::parse_quantity("9.58 mW").unwrap()));
        let mut c = p.wrap();
        assert_eq!(c.field_names(), vec!["level", "power"]);
        assert_eq!(c.field_kind("level"), Some(ValueKind::Any));
        assert_eq!(c.field_kind("nope"), None);
        // Set replaces an existing argument, any kind, and returns the old slot.
        let old = c.set("level", Slot::Const(Value::Number(0.9))).unwrap();
        assert_eq!(old, Slot::Const(Value::Number(0.4)));
        // Set on an argument the facet lacks is an error, not a create.
        assert!(matches!(c.set("nope", Slot::Const(Value::Number(1.0))), Err(LeafError::UnknownField { .. })));
        let j = serde_json::to_string(&c).unwrap();
        assert_eq!(j, r#"{"args":{"level":0.9,"power":{"q":[0.00958,"W"]}}}"#);
        let back: Facet = serde_json::from_str(&j).unwrap();
        assert_eq!(back, c);
        assert_eq!(FacetKind::Args.fields(), &[]);
        assert!(FacetKind::Args.is_dynamic() && !FacetKind::Size.is_dynamic());
    }
}
