//! What a press takes hold of besides shapes: pins, ports, joints, controls
//! and the Library's entries, and where a control's pivot goes.
use super::*;
use crate::wiring::{self, Hot, Linked, Look, Mark, Placing};
use iron_document::standard;

impl Editor {
    fn look<'a>(&'a self, v: &'a View) -> Look<'a> {
        Look {
            doc: &self.doc,
            boxes: &self.boxes,
            v,
            selected: &self.selection,
            deep: self.modifiers & 10 != 0,
            hidden: self.controls_hidden,
            hovered: self.hovered.filter(|_| self.hover_panel.as_ref() == Some(&v.id) && self.gesture.is_none()),
        }
    }

    fn takes(&self, v: &View) -> bool {
        self.drawing.tool == Tool::Select
            && self.points.is_none()
            && self.text.is_none()
            && self.crop.is_none()
            && self.placing.is_none()
            && !self.panning
            && !v.page.is_session()
            && composition::dims(self.doc.tree(), v.page) == Some(Dims::Two)
    }

    /// What is under the pointer ahead of the shapes. The selection's own
    /// handles come between controls and ports.
    pub(super) fn hot_at(&self, v: &View) -> Option<Hot> {
        if !self.takes(v) || self.doc.writes_frozen() {
            return None;
        }
        let (look, at) = (self.look(v), v.world(self.pointer));
        let screen = v.transform * at;
        look.over(screen).or_else(|| {
            let ids = select::outermost(self.doc.tree(), &self.selection);
            let mut o = tools::Overlay::default();
            let grip = transform::overlay(&self.doc, &self.boxes, &ids, v, at, &mut o).is_some();
            (!grip && self.modifiers & 1 == 0).then(|| look.under(screen)).flatten()
        })
    }

    /// Take hold of `hot`. A port, a pin or a joint waits for the pointer to
    /// move, since a click on one only selects.
    pub(super) fn hold(&mut self, panel: String, hot: Hot) {
        self.changed = true;
        match hot {
            Hot::Control(id, turn) => {
                let Some(v) = self.views.iter().find(|v| v.id == panel) else { return };
                let (page, at) = (v.page, v.world(self.pointer));
                let Some(space) = select::placed(&self.doc, id, page) else { return };
                if turn {
                    let mut grip = transform::Grip::turn(id, page, space, at);
                    grip.start(&mut self.doc, &self.boxes);
                    self.gesture = Some((panel, Gesture::Transform(grip, Some(id))));
                    return;
                }
                if !self.selection.contains(&id) {
                    self.select_one(Some(id));
                }
                let into_page = Affine::new(self.doc.world_affine(id).0) * space.inverse();
                self.begin_move(panel, page, Some(id), into_page, Click::Only(id));
            }
            hot => {
                if let Hot::Port(p) = &hot
                    && !self.selection.contains(&p.port.body)
                {
                    self.select_one(Some(p.port.body));
                }
                self.gesture = Some((panel, Gesture::Reach(hot)));
            }
        }
    }

    /// The pointer moved while holding: start what the hold was for.
    pub(super) fn pull(&mut self) {
        let Some((panel, Gesture::Reach(hot))) = self.gesture.take() else { return };
        let Some(v) = self.views.iter().find(|v| v.id == panel) else { return };
        let (page, at) = (v.page, v.world(self.press_origin));
        let port = match &hot {
            Hot::Pin(p) => {
                let link = wiring::Link::begin(&self.look(v), p.clone());
                self.gesture = Some((panel, Gesture::Link(link)));
                return;
            }
            Hot::Port(p) => p,
            Hot::Joint(j) => match j.pulls() {
                Some(p) => p,
                None => {
                    match j.carried(&self.doc) {
                        Ok(anchor) => {
                            if let Some(h) = wiring::carry(&mut self.doc, v, anchor, at) {
                                let home = composition::composition_of(self.doc.tree(), anchor);
                                let space = home.and_then(|c| select::space(&self.doc, c, page)).unwrap_or_default();
                                self.snap = None;
                                let drag = MoveDrag {
                                    handles: vec![h],
                                    into_page: space.inverse(),
                                    duplicate: None,
                                    click: Click::Keep,
                                };
                                self.gesture = Some((panel, Gesture::Drag(drag)));
                            }
                        }
                        // What is plugged into a rigid part follows it.
                        Err(body) => {
                            self.select_one(Some(body));
                            let own = Affine::new(self.doc.world_affine(body).0);
                            let into = select::placed(&self.doc, body, page).map_or(Affine::IDENTITY, |m| own * m.inverse());
                            self.begin_move(panel, page, Some(body), into, Click::Keep);
                        }
                    }
                    return;
                }
            },
            Hot::Control(..) => return,
        };
        match wiring::Plug::begin(&mut self.doc, port, at) {
            Ok(plug) => self.gesture = Some((panel, Gesture::Plug(plug))),
            Err(reason) => self.host.emit(json!({"ty":"commandFailed","id":"connect","reason":reason})),
        }
    }

    /// Follow a line drawn from a pin.
    pub(super) fn draw_link(&mut self) {
        let Some((panel, Gesture::Link(mut link))) = self.gesture.take() else { return };
        if let Some(v) = self.views.iter().find(|v| v.id == panel) {
            let at = v.world(self.pointer);
            let hit = self.gpu.as_ref().and_then(|g| g.hit(&self.doc, v, at)).map(|h| h.id);
            link.drag(&self.look(v), v.transform * at, hit);
        }
        self.gesture = Some((panel, Gesture::Link(link)));
    }

    pub(super) fn finish_link(&mut self, link: wiring::Link) {
        match link.finish() {
            Linked::Nothing => {}
            Linked::Ask { spec, part } => {
                let at = self.pointer.to_vec2() / self.dpr;
                self.host.emit(json!({"ty":"linkDrop","spec":spec,"node":part,"x":at.x,"y":at.y}));
            }
            Linked::Connect(a, b, label) => {
                let read = |l: iron_document::Leaf| self.doc.resolved(l.node, l.path);
                match iron_document::author::connect(self.doc.tree(), &read, a, b) {
                    Ok(ops) => {
                        self.commit("connect", commands::step(label, ops));
                    }
                    Err(reason) => self.host.emit(json!({"ty":"commandFailed","id":"connect","reason":reason})),
                }
            }
        }
    }

    /// The Latency panel tracks a normal draggable square in session space.
    pub(super) fn latency(&mut self, args: &[Value]) -> Result<Value, String> {
        use iron_document::{Op, OrderKey, Slot, Value as V};
        let [Value::String(panel), Value::String(fields)] = args else {
            return Err("latency expects a panel and fields".into());
        };
        let fields: Value = serde_json::from_str(fields).map_err(|e| e.to_string())?;
        let tree = self.doc.tree();
        let Some(page) = tree.roots_named(standard::LATENCY).into_iter().find(|n| n.is_session()) else {
            let id = tree.next_session_ids(1)[0];
            let last = tree.roots().last().and_then(|&r| tree.order_of(r));
            let order = last.map_or_else(OrderKey::first, OrderKey::after);
            self.doc.apply_session(standard::latency_ops(id, order)).map_err(|e| e.to_string())?;
            self.layout = true;
            self.changed = true;
            return Ok(json!({"ok":true, "ready":false}));
        };
        let Some(v) = self.views.iter().find(|v| v.id == *panel && v.page == page) else {
            return Ok(json!({"ok":true, "ready":false}));
        };
        let target = *tree.children(page).first().ok_or("missing latency target")?;
        let half = standard::LATENCY_TARGET_SIZE / 2.;
        if let Some(place) = fields.get("place") {
            let [x, y]: [f64; 2] = serde_json::from_value(place.clone()).map_err(|e| e.to_string())?;
            let p = v.transform.inverse() * Point::new(x * v.dpr, y * v.dpr);
            let set = |path: &str, n| Op::Set { id: target, path: path.parse().unwrap(), slot: Slot::Const(V::Number(n)) };
            self.doc.apply_session(vec![set("transform2d.x", p.x-half), set("transform2d.y", p.y-half)])
                .map_err(|e| e.to_string())?;
            self.changed = true;
        }
        let centre = v.transform * Affine::new(self.doc.world_affine(target).0) * Point::new(half, half);
        Ok(json!({"ok":true,"ready":true,"composition":page,"target":target,"centre":[centre.x/v.dpr,centre.y/v.dpr]}))
    }

    /// The Library's page, once something shows it, in the shell's colours.
    pub(super) fn sync_library(&mut self) {
        if !self.specs.values().any(|(spec, _)| spec == standard::LIBRARY) {
            return;
        }
        let tree = self.doc.tree();
        let named = tree.roots_named(standard::LIBRARY);
        if !named.into_iter().any(|r| r.is_session()) {
            let id = tree.next_session_ids(1)[0];
            let last = tree.roots().last().and_then(|&r| tree.order_of(r));
            let order = last.map_or_else(iron_document::OrderKey::first, iron_document::OrderKey::after);
            if let Err(e) = self.doc.apply_session(standard::library_ops(id, order)) {
                log::warn!("Cannot build the Library: {e}");
                return;
            }
            self.library = None;
            self.layout = true;
        }
        if self.library != Some(self.dark) {
            self.library = Some(self.dark);
            let ops = standard::library_theme_ops(self.doc.tree(), !self.dark);
            if let Err(e) = self.doc.apply_session(ops) {
                log::warn!("Cannot colour the Library: {e}");
            }
        }
    }

    /// The Library's entry under the pointer, if `v` shows the Library.
    /// None elsewhere, and `Some(None)` between entries.
    pub(super) fn entry(&self, v: &View) -> Option<Option<String>> {
        let tree = self.doc.tree();
        let name = |id| {
            let text = tree.get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant());
            text.and_then(|v| v.as_str()).map(str::to_owned)
        };
        if !v.page.is_session() || name(v.page).as_deref() != Some(standard::LIBRARY) {
            return None;
        }
        let hit = self.gpu.as_ref().and_then(|g| g.hit(&self.doc, v, v.world(self.pointer)));
        Some(hit.and_then(|h| name(*contexts::chain_of(tree, h.id).first()?)))
    }

    /// Drop a Library entry on the page under the pointer.
    pub(super) fn drop_entry(&mut self, key: &str) {
        let under = self.views.iter().find(|v| v.contains(self.pointer) && !v.page.is_session());
        let Some(v) = under else { return };
        let at = v.world(self.pointer);
        // On an artboard it goes into what the artboard shows.
        let Some(d) = crate::shapes::destination(&self.doc, v.page, at) else { return };
        let flat = composition::dims(self.doc.tree(), d.parent).is_some();
        let (page, p) = if flat { (d.parent, d.local * at) } else { (v.page, at) };
        match self.doc.place_standard(key, page, [p.x, p.y], iron_document::Actor::Human) {
            Ok(id) => self.select_one(Some(id)),
            Err(reason) => self.host.emit(json!({"ty":"commandFailed","id":"place","reason":reason})),
        }
    }

    pub(super) fn begin_pivot(&self, relocate: bool) -> Result<Placing, String> {
        let home = self.selection.first().and_then(|&id| composition::composition_of(self.doc.tree(), id));
        let shows = |v: &&View| home.is_some_and(|c| select::space(&self.doc, c, v.page).is_some());
        let mut views: Vec<_> = self.views.iter().filter(shows).collect();
        views.sort_by_key(|v| !v.contains(self.pointer));
        let two = |v: &&View| composition::dims(self.doc.tree(), v.page) == Some(Dims::Two);
        let v = views.first().filter(|v| two(v)).ok_or("Select something on a 2D canvas")?;
        Placing::begin(&self.look(v), relocate)
    }

    /// Say whether a pivot is being placed and whether controls show.
    pub(super) fn control_state(&mut self) {
        let placing = self.placing.as_ref().map_or("", |p| if p.relocate { "pivot" } else { "create" });
        self.host.emit(json!({"ty":"controlState","placing":placing,"visible":!self.controls_hidden}));
        self.changed = true;
    }

    /// Put the waiting pivot at the pointer, or at the selection's middle.
    pub(super) fn put_pivot(&mut self, middle: bool) {
        let Some(mut p) = self.placing.take() else { return };
        let at = self.views.iter().find(|v| v.id == p.panel).filter(|_| !middle).and_then(|v| {
            let at = p.aim(v, v.world(self.pointer), self.modifiers, self.snapping);
            p.local(&self.doc, v, at)
        });
        match p.plan(&self.doc, at) {
            Ok((ops, made)) => {
                let first = p.ids[0];
                if self.commit("place-pivot", commands::step("place control pivot", ops))
                    && let Some(id) = made
                {
                    // Inside a main, what was made shows as the main's copy.
                    let copy = first.path().first().copied().filter(|_| first.is_expanded());
                    self.select_one(Some(copy.and_then(|m| NodeId::expanded(m, id)).unwrap_or(id)));
                }
            }
            Err(reason) => self.host.emit(json!({"ty":"commandFailed","id":"place-pivot","reason":reason})),
        }
        self.control_state();
    }

    /// Drop a hold the document no longer has: someone else edited what it
    /// moves, or undid it.
    pub(super) fn check_holds(&mut self) {
        let stale = self.placing.as_ref().is_some_and(|p| {
            p.ids != self.selection
                || p.version != self.doc.authored().version()
                || self.drawing.tool != Tool::Select
        });
        if stale {
            self.placing = None;
            self.control_state();
        }
        let writes = matches!(
            self.gesture,
            Some((_, Gesture::Drag(_) | Gesture::Transform(..) | Gesture::Grip(_) | Gesture::Ends(_)))
        ) || matches!(&self.gesture, Some((_, Gesture::Space(d, _))) if d.moved)
            || matches!(self.gesture, Some((_, Gesture::Orbit(Some(_), true))))
            || matches!(&self.gesture, Some((_, Gesture::Slide(s))) if s.moved);
        if writes && self.doc.active_gesture().is_none() {
            if let Some((_, Gesture::Drag(d))) = self.gesture.take() {
                for h in &d.handles {
                    self.doc.end_drag(h);
                }
            }
            self.snap = None;
            self.changed = true;
        }
    }

    /// What each view draws of all this.
    pub(super) fn marks(&mut self) -> Vec<(String, Vec<Mark>)> {
        let mut out = Vec::new();
        let busy = self.gesture.is_some();
        let recording = iron_document::timeline_view::autokey(&self.doc);
        let mut placing = self.placing.take();
        for v in &self.views {
            if v.page.is_session() && v.contains(self.pointer)
                && self.specs.get(&v.id).is_some_and(|(s, _)| s == standard::LATENCY)
            {
                let ring = kurbo::Circle::new(v.local(self.pointer), 34. * v.dpr);
                out.push((v.id.clone(), vec![wiring::drawn(ring, 3. * v.dpr, [1., 0., 2./3., 1.], false)]));
            }
            if v.page.is_session() || composition::dims(self.doc.tree(), v.page) != Some(Dims::Two) {
                continue;
            }
            let look = self.look(v);
            let here = v.contains(self.pointer);
            let at = v.transform * v.world(self.pointer);
            let hot = self.hot.as_ref().filter(|(panel, _)| *panel == v.id && !busy).map(|(_, h)| h);
            let mut marks = if recording { wiring::recording(v) } else { vec![] };
            marks.extend(look.marks(hot, Some(at).filter(|_| here && !busy), busy));
            match &self.gesture {
                Some((panel, Gesture::Link(l))) if *panel == v.id => marks.extend(l.marks(&look)),
                Some((panel, Gesture::Plug(p))) if *panel == v.id => marks.extend(p.marks(v)),
                Some((_, Gesture::Library(key))) if here => marks.extend(wiring::ghost(key, at, v.dpr)),
                _ => {}
            }
            if let Some(p) = placing.as_mut().filter(|p| p.panel == v.id && here) {
                let to = p.aim(v, v.world(self.pointer), self.modifiers, self.snapping);
                marks.push(wiring::pivot(v.transform * to, v.dpr));
            }
            self.peer_marks(v, &mut marks);
            if !marks.is_empty() {
                out.push((v.id.clone(), marks));
            }
        }
        self.placing = placing;
        self.space_marks(&mut out);
        out
    }
}
