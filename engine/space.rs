//! Working in 3D pages: what the pointer means there, and the 2D pages that
//! stand in them. A frame on a 2D page, or a plane in a 3D one, takes a press
//! as one thing until it is gone into, by a double click or with Ctrl or
//! Command.
use super::*;
use crate::{
    gizmo::{self, Drag, Gizmo, Part},
    stage::{self, Stage},
    wiring::Mark,
};
use glam::{DMat3, DVec3};

#[derive(Default)]
pub(super) struct Space {
    /// The frames and planes gone into in a panel, the outermost first.
    pub entered: Option<(String, Vec<NodeId>)>,
    /// Those the pointer is seen through now.
    way: Vec<NodeId>,
    /// The 3D page under the pointer.
    pub stage: Option<Stage>,
    /// What is under it there, and where.
    under: Option<(NodeId, DVec3)>,
    pub hot: Option<Part>,
    /// Every 2D page that stands in a shown 3D one: its embed and itself, those
    /// inside another first.
    planes: Vec<(NodeId, NodeId)>,
}

/// The 2D pages standing in what `page` shows, those inside another first.
pub fn standing(tree: iron_document::Tree<'_>, page: NodeId, out: &mut Vec<(NodeId, NodeId)>) {
    let three = composition::dims(tree, page) == Some(Dims::Three);
    for e in composition::embeds_in(tree, page) {
        let Some(source) = composition::embedded(tree, e) else { continue };
        let flat = composition::dims(tree, source) == Some(Dims::Two);
        if out.iter().any(|p| p.0 == e) || three && !flat {
            continue;
        }
        standing(tree, source, out);
        if three {
            out.push((e, source));
        }
    }
}

/// Dragging a solid that a code model draws: it follows the pointer along the
/// axes its drag names, and the model draws it where the values say.
pub(super) struct Slide {
    stage: Stage,
    along: Vec<(DVec3, iron_document::handle::Entry)>,
    from: DVec3,
    pub moved: bool,
}

impl Slide {
    fn of(doc: &mut Store, stage: &Stage, id: NodeId, from: DVec3) -> Option<Self> {
        let scene = doc.tree().parent_of(doc.tree().parent_of(id)?)?;
        let turn = stage::pose(doc, scene).matrix3;
        let along: Vec<_> = [("x", turn.x_axis), ("y", turn.y_axis)]
            .into_iter()
            .filter_map(|(k, axis)| Some((axis, doc.solid_drag(id, k)?)))
            .collect();
        (!along.is_empty()).then(|| Self { stage: stage.clone(), along, from, moved: false })
    }
    fn ids(&self) -> Vec<NodeId> {
        self.along.iter().map(|(_, e)| e.source.node).collect()
    }
    fn update(&mut self, doc: &mut Store, at: Point, dpr: f64) {
        let ray = self.stage.ray(at);
        let near = self.stage.pixel(self.from).unwrap_or(0.) * 6. * dpr;
        // Two axes make a plane, one a rail.
        let on = match self.along[..] {
            [(x, _), (y, _)] => ray.meets(self.from, x.cross(y)).map(|p| p - self.from),
            _ => None,
        };
        for (axis, e) in &mut self.along {
            let by = on.map(|p| p.dot(*axis) / axis.length_squared()).or_else(|| ray.nearest(self.from, *axis));
            e.near = near / axis.length();
            if let Some(Err(why)) = by.map(|by| doc.preview_entry(e, by)) {
                log::warn!("cannot drag: {why}");
            }
        }
    }
}

/// How much of its page a plane shows: its frame, or what is there.
pub fn region(doc: &Store, boxes: &boxes::Boxes, embed: NodeId) -> Rect {
    let r = select::own(doc, boxes, embed).unwrap_or_default().abs();
    if r.is_finite() && r.area() > 0. { r } else { Rect::new(0., 0., 100., 100.) }
}

const DENSITY: (f64, f64) = (0.25, 4.);
const MAX_SIDE: f64 = 4096.;

impl View {
    /// A 2D page standing in a 3D one, drawn at `density` px per document px.
    pub fn standing(id: String, embed: NodeId, page: NodeId, dpr: f64) -> Self {
        Self {
            id,
            page,
            rect: [0, 0, 1, 1],
            transform: Affine::IDENTITY,
            orbit: [0.; 2],
            plane: Some(embed),
            region: Rect::ZERO,
            through: None,
            covered: false,
            dpr,
            policy: Values::default(),
            rest: Default::default(),
            fit: crate::editor::Fit::No,
        }
    }
    pub fn fit(&mut self, region: Rect, density: f64) {
        let density = density.min(MAX_SIDE / region.width().max(region.height()));
        self.region = region;
        let side = |n: f64| (n * density).round().max(1.) as u32;
        self.rect = [0, 0, side(region.width()), side(region.height())];
        self.transform = Affine::scale(density) * Affine::translate(-region.origin().to_vec2());
    }
    /// The canvas's pixels to its own.
    fn lens(&self) -> Option<DMat3> {
        let flat = |m: Affine| {
            let [a, b, c, d, e, f] = m.as_coeffs();
            DMat3::from_cols(DVec3::new(a, b, 0.), DVec3::new(c, d, 0.), DVec3::new(e, f, 1.))
        };
        match (self.plane, self.through) {
            (None, _) => Some(flat(Affine::translate((-(self.rect[0] as f64), -(self.rect[1] as f64))))),
            (Some(_), Some(m)) => Some(flat(self.transform) * m),
            (Some(_), None) => None,
        }
    }
}

impl Editor {
    /// The panel under the pointer, whatever stands in it.
    pub(super) fn panel_at(&self) -> Option<usize> {
        self.views.iter().position(|v| v.plane.is_none() && v.over(self.pointer))
    }

    /// List the 2D pages standing in what is shown, after the panels.
    pub(super) fn stand(&mut self, mut old: Vec<View>) {
        let tree = self.doc.tree();
        let mut found = vec![];
        for v in &self.views {
            standing(tree, v.page, &mut found);
        }
        for &(embed, page) in &found {
            let kept = old.iter().position(|v| v.plane == Some(embed) && v.page == page);
            self.views.push(match kept {
                Some(i) => old.swap_remove(i),
                None => View::standing(format!("plane:{embed}"), embed, page, self.dpr),
            });
        }
        self.space.planes = found;
    }

    /// Every 3D page a view shows itself or in a frame on its page.
    fn stages_in(gpu: &mut panels::Panels, doc: &Store, v: &View, out: &mut Vec<Stage>) {
        let tree = doc.tree();
        if composition::dims(tree, v.page) == Some(Dims::Three) {
            out.extend(gpu.stage(doc, v, None));
            return;
        }
        for e in composition::embeds_in(tree, v.page) {
            let three = composition::embedded(tree, e).is_some_and(|c| composition::dims(tree, c) == Some(Dims::Three));
            if three && let Some(m) = select::placed(doc, e, v.page) {
                out.extend(gpu.stage(doc, v, Some((e, v.transform * m))));
            }
        }
    }

    /// Draw each plane as finely as the closest look at it needs.
    /// True when one was not seen yet, so the next frame knows better.
    pub(super) fn fit_planes(&mut self, delta: &iron_document::Changes, refresh: bool) -> bool {
        let Some(gpu) = &mut self.gpu else { return false };
        let held = self.gesture.is_some() || self.doc.active_gesture().is_some();
        let mut fresh = iron_document::tables::HashSet::default();
        for v in self.views.iter_mut().filter(|v| v.plane.is_some()) {
            if v.region.area() == 0. {
                fresh.insert(v.plane);
            }
            if !held || v.region.area() == 0. {
                v.region = region(&self.doc, &self.boxes, v.plane.unwrap());
            }
        }
        let regions = self.views.iter().filter_map(|v| Some((v.plane?, v.region))).collect();
        gpu.compose(&self.doc, regions, delta, refresh, held, &mut self.work);
        if self.space.planes.is_empty() {
            return false;
        }
        let mut again = false;
        let doc = &self.doc;
        let panels = self.views.iter().take_while(|v| v.plane.is_none()).count();
        let mut stages = vec![];
        for v in &self.views[..panels] {
            Self::stages_in(gpu, doc, v, &mut stages);
        }
        // From the outside in: how large a plane shows says how large what is
        // in it does.
        for i in (panels..self.views.len()).rev() {
            let v = &mut self.views[i];
            let embed = v.plane.unwrap();
            let r = v.region;
            let home = composition::composition_of(doc.tree(), embed);
            let pose = stage::pose(doc, embed);
            let corners = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(x, y)| {
                let unit = 1. / stage::PX_PER_UNIT;
                pose.transform_point3(DVec3::new(x * r.width() * unit, -y * r.height() * unit, 0.))
            });
            let mut need = 0f64;
            for s in stages.iter().filter(|s| Some(s.page) == home) {
                let at = corners.map(|c| s.project(c));
                for (a, b, long) in [(0, 1, r.width()), (1, 2, r.height()), (2, 3, r.width()), (3, 0, r.height())] {
                    // Passing the camera is as close as it gets.
                    need = need.max(at[a].zip(at[b]).map_or(DENSITY.1, |(a, b)| a.distance(b) / long));
                }
            }
            let has = v.transform.as_coeffs()[0];
            let new = fresh.contains(&v.plane);
            again |= need == 0. && new;
            let density = if !new && need <= has && need > has * 0.6 {
                has
            } else {
                2f64.powf((need.clamp(DENSITY.0, DENSITY.1).log2() * 2.).ceil() / 2.)
            };
            v.dpr = self.dpr;
            v.fit(r, density);
            Self::stages_in(gpu, doc, &self.views[i], &mut stages);
        }
        again
    }

    /// Find what the pointer is over in space, going into what is open to it.
    /// What a gesture holds stays as it was seen when it began.
    pub(super) fn aim(&mut self) {
        if self.gesture.is_some() {
            return;
        }
        for v in &mut self.views {
            v.covered = false;
            v.through = None;
        }
        let space = &mut self.space;
        (space.stage, space.under, space.hot) = (None, None, None);
        space.way.clear();
        let Some(mut i) = self.panel_at() else { return };
        let panel = &self.views[i].id;
        let path = self.space.entered.as_ref().filter(|e| e.0 == *panel).map_or(vec![], |e| e.1.clone());
        let deep = self.modifiers & 10 != 0;
        let Some(gpu) = &mut self.gpu else { return };
        let (doc, space) = (&self.doc, &mut self.space);
        let select = self.drawing.tool == Tool::Select;
        // A frame whose context calls it open takes a press inside.
        let ready = |id: NodeId| {
            let chain = contexts::chain_of(doc.tree(), id);
            !chain.is_empty() && doc.resolver().values(&chain, chain.len() - 1).is(Field::SELECT, "open")
        };
        for _ in 0..16 {
            let v = &self.views[i];
            let at = v.local(self.pointer);
            let open = |id: NodeId, way: &[NodeId]| deep || ready(id) || path.starts_with(way) && path.get(way.len()) == Some(&id);
            let stage = if composition::dims(doc.tree(), v.page) == Some(Dims::Three) {
                gpu.stage(doc, v, None)
            } else {
                // Nothing further in is open, so what is under it can wait.
                if !deep && path.len() <= space.way.len() && !composition::embeds_in(doc.tree(), v.page).into_iter().any(ready) {
                    return;
                }
                let hit = gpu.hit(doc, v, v.world(self.pointer)).filter(|h| h.embed && select);
                let Some(hit) = hit.filter(|h| open(h.id, &space.way)) else { return };
                space.way.push(hit.id);
                gpu.stage(doc, v, Some((hit.id, v.transform * hit.world)))
            };
            let Some(stage) = stage else { return };
            let ids = gizmo_ids(doc, &self.selection, stage.page);
            if select && !doc.writes_frozen() {
                space.hot = Gizmo::on(doc, &stage, &ids, self.dpr).and_then(|g| g.hit(at));
            }
            space.under = gpu.cast(stage.page, &stage.ray(at));
            let plane = space.under.filter(|u| space.hot.is_none() && open(u.0, &space.way));
            let next = plane.and_then(|(id, _)| {
                let j = self.views.iter().position(|v| v.plane == Some(id))?;
                let on = stage.onto(&stage::pose(doc, id), self.views[j].region.origin())?;
                Some((j, id, on * v.lens()?))
            });
            let Some((j, id, through)) = next else {
                space.stage = Some(stage);
                return;
            };
            space.way.push(id);
            space.under = None;
            self.views[i].covered = true;
            self.views[j].through = Some(through);
            i = j;
        }
    }

    /// What a press would select in the 3D page under the pointer.
    fn aimed(&self, enter: bool) -> Option<NodeId> {
        let (id, _) = self.space.under?;
        interaction::target(&self.doc, id, &self.selection, self.modifiers & 10 != 0, enter)
    }

    /// The pointer moved over a 3D page. False when it is not over one.
    pub(super) fn hover_space(&mut self) -> bool {
        let was = self.space.hot;
        self.aim();
        self.changed |= was != self.space.hot;
        let Some(stage) = &self.space.stage else { return false };
        let panel = stage.view.clone();
        self.changed |= self.hot.take().is_some();
        let hover = self.aimed(false).filter(|_| self.space.hot.is_none());
        self.cross(self.space.under.map(|u| u.0));
        let panel = hover.map(|_| panel);
        if self.hovered != hover || panel != self.hover_panel || self.reset {
            self.hovered = hover;
            self.hover_panel = panel;
            self.changed = true;
            self.host.emit(json!({"ty":"hover","list":hover.into_iter().collect::<Vec<_>>()}));
        }
        true
    }

    /// Stay in what the press went through, and leave the rest.
    pub(super) fn settle(&mut self) {
        let way = self.space.way.clone();
        self.space.entered = self.panel_at().filter(|_| !way.is_empty()).map(|i| (self.views[i].id.clone(), way));
    }

    /// Go into a frame or a plane, and press what is there.
    pub(super) fn go_into(&mut self, embed: NodeId) {
        let Some(i) = self.panel_at() else { return };
        let mut way = self.space.way.clone();
        way.push(embed);
        self.space.entered = Some((self.views[i].id.clone(), way));
        self.last_press = None;
        self.changed = true;
        self.hover_dirty = true;
        self.down(false);
    }

    /// Leave the innermost frame or plane when nothing in it is left to climb
    /// to, and select it.
    pub(super) fn leave(&mut self) -> bool {
        let Some((_, path)) = &mut self.space.entered else { return false };
        let Some(&embed) = path.last() else { return false };
        let tree = self.doc.tree();
        let source = composition::embedded(tree, embed);
        if !self.selection.iter().all(|&id| tree.parent_of(id) == source) {
            return false;
        }
        path.pop();
        if path.is_empty() {
            self.space.entered = None;
        }
        self.select_one(Some(embed).filter(|&e| tree.is_live(e)));
        self.hover_dirty = true;
        true
    }

    /// A press in a 3D page: on a handle, on something, or beside everything,
    /// which turns the view.
    pub(super) fn press_space(&mut self) {
        let Some(stage) = self.space.stage.clone() else { return };
        let Some(v) = self.views.iter().find(|v| v.id == stage.view) else { return };
        let (panel, at) = (v.id.clone(), v.local(self.pointer));
        let frozen = self.doc.writes_frozen();
        if let Some(part) = self.space.hot.filter(|_| !frozen) {
            let ids = gizmo_ids(&self.doc, &self.selection, stage.page);
            if let Some(d) = Drag::part(&self.doc, &stage, &ids, part, at, self.dpr) {
                self.gesture = Some((panel, Gesture::Space(Box::new(d), Click::Keep)));
                self.changed = true;
            }
            return;
        }
        if let Some((id, _)) = self.space.under
            && self.announce(id)
        {
            return;
        }
        let Some(v) = self.views.iter().find(|v| v.id == panel) else { return };
        let twice = double_press(self.last_press, self.pointer, v);
        self.last_press = Some((self.pointer, now_ms()));
        let Some(id) = self.aimed(twice) else {
            self.gesture = Some((panel, Gesture::Orbit(stage.frame, false)));
            return;
        };
        if twice && self.selection.contains(&id) && self.space.planes.iter().any(|p| p.0 == id) {
            self.go_into(id);
            return;
        }
        // A model's solid slides along the axis its drag names.
        if !frozen
            && let Some(at) = self.space.under.map(|u| u.1)
            && let Some(slide) = Slide::of(&mut self.doc, &stage, id, at)
        {
            self.gesture = Some((panel, Gesture::Slide(slide)));
            self.changed = true;
            return;
        }
        let click = self.pick(id);
        let mut ids = if frozen { vec![] } else { self.movers(Some(id)) };
        ids.retain(|&n| gizmo::movable(&self.doc, n));
        let on = self.space.under.map(|u| u.1).filter(|_| !ids.is_empty());
        // What cannot be moved turns the view, as empty space does.
        let Some(on) = on else {
            self.click(click);
            self.gesture = Some((panel, Gesture::Orbit(stage.frame, false)));
            return;
        };
        let ground = self.modifiers & 2 != 0;
        let drag = Drag::body(&self.doc, &stage, &ids, on, ground);
        self.gesture = Some((panel, Gesture::Space(Box::new(drag), click)));
        self.changed = true;
    }

    /// Follow the pointer with what a press in a 3D page took.
    pub(super) fn drag_space(&mut self, delta: kurbo::Vec2) {
        let Some((panel, mut gesture)) = self.gesture.take() else { return };
        let i = self.views.iter().position(|v| v.id == panel);
        let far = i.is_some_and(|i| self.press_origin.distance(self.pointer) > self.views[i].slop());
        let unkeyed = i.is_some_and(|i| self.views[i].policy.is(Field::ANIMATE_KEYS, "off"));
        match (&mut gesture, i) {
            (Gesture::Space(d, _), Some(i)) if far || d.moved => {
                if !d.moved {
                    self.doc.begin_gesture(&d.ids());
                    if unkeyed {
                        self.doc.unkeyed_gesture();
                    }
                }
                let at = self.views[i].local(self.pointer);
                if at.is_finite() {
                    d.update(&mut self.doc, at, self.modifiers & 1 != 0);
                }
                self.changed = true;
            }
            (Gesture::Slide(s), Some(i)) if far || s.moved => {
                if !s.moved {
                    self.doc.begin_gesture(&s.ids());
                    if unkeyed {
                        self.doc.unkeyed_gesture();
                    }
                    s.moved = true;
                }
                let at = self.views[i].local(self.pointer);
                if at.is_finite() {
                    s.update(&mut self.doc, at, self.dpr);
                }
                self.changed = true;
            }
            (Gesture::Orbit(frame, moved), Some(i)) if far || *moved => {
                let by = if *moved { delta } else { self.pointer - self.press_origin } * 0.01 / self.dpr;
                let turn = |[yaw, pitch]: [f64; 2]| {
                    let tilt = panels::PITCH as f64;
                    [yaw - by.x, (pitch + by.y + tilt).clamp(-1.5, 1.5) - tilt]
                };
                match frame {
                    None => {
                        let o = &mut self.views[i].orbit;
                        *o = turn(o.map(f64::from)).map(|n| n as f32);
                    }
                    Some(embed) if self.turns(*embed) => {
                        let tilt = panels::PITCH as f64;
                        if !*moved {
                            self.doc.begin_gesture(&[*embed]);
                            if unkeyed {
                                self.doc.unkeyed_gesture();
                            }
                        }
                        let [yaw, pitch] = turn([self.orbit(*embed, "yaw", 0.), self.orbit(*embed, "pitch", tilt) - tilt]);
                        self.set_orbit(*embed, &[("yaw", yaw), ("pitch", pitch + tilt)]);
                    }
                    Some(_) => {}
                }
                *moved = true;
                self.changed = true;
            }
            _ => {}
        }
        self.gesture = Some((panel, gesture));
    }

    fn orbit(&self, embed: NodeId, field: &str, default: f64) -> f64 {
        let read = self.doc.resolved(embed, format!("orbit.{field}").parse().unwrap());
        read.and_then(|v| v.as_f64()).filter(|n| n.is_finite()).unwrap_or(default)
    }
    fn set_orbit(&mut self, embed: NodeId, to: &[(&str, f64)]) {
        for &(field, n) in to {
            let path = format!("orbit.{field}").parse().unwrap();
            if let Err(why) = self.doc.preview_target(embed, path, iron_document::Value::Number(n)) {
                log::debug!("{embed} cannot orbit: {why}");
            }
        }
    }
    /// Whether a frame's view can turn. Gives it an orbit if it has none.
    fn turns(&mut self, embed: NodeId) -> bool {
        let tree = self.doc.tree();
        if self.doc.writes_frozen() {
            return false;
        }
        if tree.has(embed, iron_document::FacetKind::Orbit) {
            return true;
        }
        let number = |n: f64| iron_document::Slot::Const(iron_document::Value::Number(n));
        let mut orbit = iron_document::facet::Orbit::default();
        orbit.yaw = number(0.);
        orbit.pitch = number(panels::PITCH as f64);
        orbit.zoom = number(1.);
        let facet = iron_document::facet::LeafStruct::wrap(orbit);
        self.commit("orbit", commands::step("orbit", vec![iron_document::Op::AddFacet { id: embed, facet }]))
    }

    /// The wheel over a frame gone into brings its view closer.
    pub(super) fn zoom_space(&mut self, delta: f64) -> bool {
        self.aim();
        let Some((embed, panel)) = self.space.stage.as_ref().and_then(|s| Some((s.frame?, s.view.clone()))) else {
            return false;
        };
        // Over a frame nobody has pressed in, the wheel is the page's.
        if self.space.entered.as_ref().is_none_or(|e| !e.1.contains(&embed)) {
            return false;
        }
        if self.turns(embed) {
            if self.gesture.is_none() {
                self.doc.begin_gesture(&[embed]);
            }
            let zoom = self.orbit(embed, "zoom", 1.).max(0.05);
            self.set_orbit(embed, &[("zoom", (zoom * (-delta * 0.002).exp()).clamp(0.05, 50.))]);
            self.gesture = Some((panel, Gesture::Wheel(now_ms(), "zoom".into())));
            self.changed = true;
        }
        true
    }

    pub(super) fn finish_space(&mut self, drag: Drag, click: Click, cancel: bool) {
        if !drag.moved {
            if !cancel {
                self.click(click);
            }
            return;
        }
        if cancel {
            self.doc.cancel_gesture();
            return;
        }
        let verb = drag.part.map_or("move", Part::verb);
        let label = select::label(self.doc.tree(), verb, &drag.ids());
        self.commit_held(verb, label);
    }
    pub(super) fn finish_orbit(&mut self, frame: Option<NodeId>, moved: bool, cancel: bool) {
        match (moved, cancel) {
            (false, false) if self.modifiers & 1 == 0 && self.space.under.is_none() => self.select(vec![]),
            (true, true) if frame.is_some() => self.doc.cancel_gesture(),
            (true, false) if frame.is_some() => self.commit_held("orbit", "orbit".into()),
            _ => {}
        }
    }
    pub(super) fn finish_slide(&mut self, s: Slide, cancel: bool) {
        match (s.moved, cancel) {
            (false, _) => {}
            (true, true) => self.doc.cancel_gesture(),
            (true, false) => self.commit_held("drag", select::label(self.doc.tree(), "set", &s.ids())),
        }
    }
    fn commit_held(&mut self, id: &str, label: String) {
        let ts = crate::host::timestamp();
        if let Some(Err(e)) = self.doc.commit_gesture(label, iron_document::Actor::Human, ts) {
            self.host.emit(json!({"ty":"commandFailed","id":id,"reason":format!("{e:?}")}));
        }
    }

    /// The boxes round what is selected and hovered in 3D pages, and the
    /// handles, by view.
    pub(super) fn space_marks(&mut self, out: &mut Vec<(String, Vec<Mark>)>) {
        let Some(gpu) = &mut self.gpu else { return };
        let (doc, tree) = (&self.doc, self.doc.tree());
        let mut stages = vec![];
        for v in &self.views {
            if composition::dims(tree, v.page) == Some(Dims::Three) {
                stages.extend(gpu.stage(doc, v, None));
            }
        }
        // A frame shows them once it is gone into.
        if let Some((panel, path)) = &self.space.entered {
            let mut at = self.views.iter().find(|v| v.id == *panel);
            for &e in path {
                let Some(v) = at else { break };
                at = self.views.iter().find(|v| v.plane == Some(e));
                if at.is_none()
                    && let Some(m) = select::placed(doc, e, v.page)
                {
                    let stage = gpu.stage(doc, v, Some((e, v.transform * m)));
                    // What stands in the frame's page is next on the way.
                    at = Some(v).filter(|_| stage.is_some());
                    stages.extend(stage);
                }
            }
        }
        let drag = match &self.gesture {
            Some((_, Gesture::Space(d, _))) => Some(d),
            _ => None,
        };
        let turning = matches!(self.gesture, Some((_, Gesture::Orbit(_, true))));
        for s in stages {
            let mut marks = vec![];
            let k = self.dpr;
            let mut boxed = |id: NodeId, width: f64, color: [f32; 4]| {
                let ids = if gpu.own_box(s.page, id).is_some() { vec![id] } else { tree.descendants(id) };
                let mut path = kurbo::BezPath::new();
                for n in ids {
                    if let Some((c, half)) = gpu.own_box(s.page, n) {
                        path.extend(stage::edges(&s, &stage::pose(doc, n), c.as_dvec3(), half.as_dvec3()));
                    }
                }
                if !path.is_empty() {
                    marks.push(Mark { path, fill: None, stroke: Some((width, color, false)), within: None });
                }
            };
            let here = |id: &NodeId| composition::composition_of(tree, *id) == Some(s.page);
            let blue = [0.05, 0.6, 1., 1.];
            if let Some(h) = self.hovered.filter(|h| here(h) && !self.selection.contains(h) && self.gesture.is_none()) {
                boxed(h, 1.5 * k, [0.05, 0.6, 1., 0.6]);
            }
            for &id in self.selection.iter().filter(|id| here(id)) {
                boxed(id, 1.25 * k, blue);
            }
            // Handles stay out of the way of what they are not for.
            let shown = !doc.writes_frozen()
                && !turning
                && self.drawing.tool == Tool::Select
                && drag.is_none_or(|d| d.part.is_some());
            let ids = gizmo_ids(doc, &self.selection, s.page);
            if shown && let Some(g) = Gizmo::on(doc, &s, &ids, k) {
                let held = drag.and_then(|d| d.part);
                let lit = held.or(self.space.hot);
                marks.extend(g.shapes(lit, held.is_some()).into_iter().map(|g| Mark {
                    path: g.path,
                    fill: g.width.is_none().then_some(g.color),
                    stroke: g.width.map(|w| (w, g.color, false)),
                    within: None,
                }));
            }
            if s.frame.is_some() {
                marks.iter_mut().for_each(|m| m.within = Some(s.bounds));
            }
            if marks.is_empty() {
                continue;
            }
            match out.iter_mut().find(|(id, _)| *id == s.view) {
                Some((_, all)) => all.extend(marks),
                None => out.push((s.view.clone(), marks)),
            }
        }
    }
}

/// What the handles on a 3D page are for: the selection, if it all stands there.
fn gizmo_ids(doc: &Store, selection: &[NodeId], page: NodeId) -> Vec<NodeId> {
    let tree = doc.tree();
    let ids = select::outermost(tree, selection);
    let fit = |&id: &NodeId| {
        gizmo::stands(doc, id) && composition::composition_of(tree, id) == Some(page) && interaction::movable(doc, id)
    };
    if ids.iter().all(fit) { ids } else { vec![] }
}
