//! Commands (`iron_document::commands`) and the select tool's keys: what each
//! does to the selection, and the right-click menu that offers them.
use super::*;
use crate::select;
use iron_document::{
    Actor, Op, TransactionInput,
    commands::{self, Clip, Runs},
    copy, interaction::KeyAction, table,
};
use kurbo::Vec2;

/// How far a view zooms, CSS px per page px.
pub(super) const ZOOM: (f64, f64) = (0.05, 64.);

pub(super) fn step(label: impl Into<String>, ops: Vec<Op>) -> TransactionInput {
    TransactionInput {
        label: label.into(),
        actor: Actor::Human,
        ts: 0,
        idempotency_key: None,
        ops,
        exact: false,
    }
}

/// A command that is one step, and what it leaves selected (nothing: as it
/// was).
type Plan = Result<(TransactionInput, Vec<NodeId>), String>;

impl Editor {
    pub(super) fn select(&mut self, ids: Vec<NodeId>) {
        self.selection = ids;
        let selected: Vec<_> = self.selection.iter().map(|&n| (n, Default::default())).collect();
        let _ = self.doc.set_selection(&selected);
        self.changed = true;
    }

    /// The view a command or key acts on: under the pointer, else one showing
    /// the selection, else the first.
    fn active_view(&self) -> Option<&View> {
        let home = self
            .selection
            .first()
            .and_then(|&id| composition::composition_of(self.doc.tree(), id));
        let views = || self.views.iter();
        views()
            .find(|v| v.contains(self.pointer))
            .or_else(|| views().find(|v| Some(v.page) == home))
            .or_else(|| views().next())
    }

    /// The step command `id` would make now. None when it is not one step.
    /// A menu makes the same plan and drops it, so a disabled item says
    /// exactly why running it would fail.
    fn plan(&self, id: &str) -> Option<Plan> {
        let (doc, tree, ids) = (&self.doc, self.doc.tree(), &self.selection);
        let flat = self
            .active_view()
            .is_some_and(|v| composition::dims(tree, v.page) == Some(Dims::Two));
        let one_step = |label: &str, made: Result<(Vec<Op>, Vec<NodeId>), String>| {
            made.map(|(ops, select)| (step(label, ops), select))
        };
        let plan = match id {
            "layout" | "group" | "ungroup" if !flat => Err("Open a 2D view first".into()),
            "layout" | "make-component" | "group" | "ungroup" | "front" | "back" | "duplicate" if ids.is_empty() => {
                Err("Select something first".into())
            }
            "layout" => one_step(
                "add auto layout",
                iron_document::layout::add_ops(tree, &|n| doc.extent(n), ids).map(|(ops, g)| (ops, vec![g])),
            ),
            "make-component" => doc
                .make_component(ids, "component", Actor::Human)
                .map(|(made, input)| (input, vec![made.picture])),
            "group" => one_step("group", commands::group_ops(tree, ids).map(|(ops, g)| (ops, vec![g]))),
            "ungroup" => one_step(
                "ungroup",
                commands::ungroup_ops(tree, &|l| doc.beneath_text(l).unwrap_or_else(|| doc.resolved(l.node, l.path)), ids),
            ),
            "front" => one_step("bring to front", commands::restack_ops(tree, ids, true).map(|o| (o, vec![]))),
            "back" => one_step("send to back", commands::restack_ops(tree, ids, false).map(|o| (o, vec![]))),
            "duplicate" => copy::duplicate(doc, ids)
                .map(|p| (step(select::label(tree, "duplicate", ids), p.ops), p.roots)),
            "draw-on" => match ids[..] {
                [one] => one_step(
                    "draw on",
                    iron_document::timeline_view::draw_on_ops(doc, one, 1.).map(|o| (o, vec![])),
                ),
                _ => Err("Select one shape".into()),
            },
            _ => return None,
        };
        Some(plan)
    }

    fn available(&self, id: &str) -> Result<(), String> {
        let Some(c) = commands::find(id) else {
            return Err(format!("Unknown command {id}"));
        };
        if self.doc.writes_frozen() && !matches!(id, "copy" | "copy-svg") && c.selection {
            return Err("This view is read-only".into());
        }
        if let Some(plan) = self.plan(id) {
            return plan.map(|_| ());
        }
        match id {
            "create-control" | "place-pivot" => self.begin_pivot(id == "place-pivot").map(|_| ()),
            _ if c.selection && self.selection.is_empty() => Err("Select something first".into()),
            "undo" if !self.doc.history().can_undo() && !self.doc.can_untry() => Err("Nothing to undo".into()),
            "redo" if !self.doc.history().can_redo() => Err("Nothing to redo".into()),
            _ => Ok(()),
        }
    }

    /// Commit one step made by hand. False, having said why, when refused.
    pub(super) fn commit(&mut self, id: &str, mut input: TransactionInput) -> bool {
        input.ts = crate::host::timestamp();
        self.changed = true;
        match self.doc.apply(input) {
            Ok(_) => true,
            Err(errors) => {
                let reason: Vec<_> = errors.iter().map(ToString::to_string).collect();
                self.host.emit(json!({"ty":"commandFailed","id":id,"reason":reason.join("; ")}));
                false
            }
        }
    }

    pub(super) fn command(&mut self, id: &str) {
        if matches!(id, "cancel-pivot" | "pivot-centre") {
            if id == "pivot-centre" {
                self.put_pivot(true);
            } else if self.placing.take().is_some() {
                self.control_state();
            }
            return;
        }
        if self.gesture.is_some() {
            return;
        }
        // Typed words end first, so the command sees the text as written.
        self.finish_text(false);
        if let Err(reason) = self.available(id) {
            self.host.emit(json!({"ty":"commandFailed","id":id,"reason":reason}));
            return;
        }
        if let Some(plan) = self.plan(id) {
            let (input, select) = plan.expect("available");
            if self.commit(id, input) && !select.is_empty() {
                self.select(select);
            }
            return;
        }
        match id {
            "copy" => {
                self.cut = None;
                self.copy_shapes();
            }
            "cut" => {
                self.cut = self.copy_shapes();
                if self.cut.is_some() {
                    let ids = select::outermost(self.doc.tree(), &self.selection);
                    let label = select::label(self.doc.tree(), "cut", &self.selection);
                    let ops = ids.into_iter().map(|id| Op::Delete { id }).collect();
                    if self.commit("cut", step(label, ops)) {
                        self.select(vec![]);
                    }
                }
            }
            "copy-svg" => {
                let scope = iron_svg::Scope::Nodes(self.selection.clone());
                let text = iron_svg::export(&self.doc, &scope).map(|out| out.svg).unwrap_or_else(|reason| {
                    self.host.emit(json!({"ty":"commandFailed","id":id,"reason":reason}));
                    String::new()
                });
                self.host.emit(json!({"ty":"clipboard","text":text}));
            }
            "select-all" => {
                let Some(page) = self.active_view().map(|v| v.page) else {
                    return;
                };
                if composition::dims(self.doc.tree(), page) == Some(Dims::Two) {
                    self.points = None;
                    self.select(select::all(&self.doc, self.selection.first().copied(), page));
                }
            }
            "zoom-fit" | "zoom-selection" | "zoom-100" | "zoom-in" | "zoom-out" => self.zoom(id),
            "create-control" | "place-pivot" => {
                self.finish(true);
                self.points = None;
                self.placing = self.begin_pivot(id == "place-pivot").ok();
                self.control_state();
            }
            "show-controls" => {
                self.controls_hidden = !self.controls_hidden;
                self.control_state();
            }
            _ => self.host.emit(json!({"ty":"commandFailed","id":id,"reason":"Not available in this engine yet"})),
        }
    }

    fn zoom(&mut self, id: &str) {
        let home = self
            .selection
            .first()
            .and_then(|&n| composition::composition_of(self.doc.tree(), n));
        let shows = self.views.iter().find(|v| v.plane.is_none() && Some(v.page) == home).map(|v| v.id.clone());
        let target = shows
            .filter(|_| id == "zoom-selection")
            .or_else(|| self.panel_at().map(|i| self.views[i].id.clone()))
            .or_else(|| self.active_view().map(|v| v.id.clone()));
        let Some(v) = self.views.iter_mut().find(|v| Some(&v.id) == target.as_ref()) else {
            return;
        };
        let (w, h) = (v.rect[2] as f64, v.rect[3] as f64);
        // Fitting the timeline fits its clips in time. It has no other zoom.
        if self.timeline.as_ref().is_some_and(|(page, _)| *page == v.page) {
            if id == "zoom-fit"
                && let Err(e) = iron_document::timeline_view::fit(&mut self.doc, w / v.transform.as_coeffs()[0])
            {
                log::warn!("Cannot fit the timeline: {e}");
            }
            self.changed = true;
            return;
        }
        if composition::dims(self.doc.tree(), v.page) != Some(Dims::Two) {
            return;
        }
        let now = v.transform.as_coeffs()[0] / v.dpr;
        let middle = Point::new(w / 2., h / 2.);
        let (at, z) = match id {
            "zoom-fit" | "zoom-selection" => {
                let r = if id == "zoom-fit" {
                    self.gpu.as_ref().and_then(|g| g.extent(v.page))
                } else {
                    select::frame(&self.doc, &self.boxes, &self.selection, v.page)
                };
                let Some(r) = r else { return };
                // Room around it, a twentieth on each side.
                let fit = |space: f64, size: f64| space / (size.max(1e-6) * 1.1);
                (r.center(), fit(w, r.width()).min(fit(h, r.height())) / v.dpr)
            }
            "zoom-100" => (v.transform.inverse() * middle, 1.),
            _ => (
                v.transform.inverse() * middle,
                now * if id == "zoom-in" { 2. } else { 0.5 },
            ),
        };
        let z = z.clamp(ZOOM.0, ZOOM.1) * v.dpr;
        let to = middle.to_vec2() - at.to_vec2() * z;
        v.transform = Affine::translate((to.x.round(), to.y.round())) * Affine::scale(z);
        v.rest = Vec2::ZERO;
        v.fit = Fit::No;
        self.changed = true;
        self.hover_dirty = true;
    }

    /// Answer a right-click: select what it is on, then offer the view's menu.
    pub(super) fn menu(&mut self) {
        self.finish_text(false);
        let Some(v) = self.views.iter().find(|v| v.contains(self.pointer)) else {
            return;
        };
        let (panel, menu) = (v.id.clone(), v.policy.get(Field::MENU).to_owned());
        if self.gesture.is_none() {
            let inside = select::inside(&self.doc, &self.boxes, &self.selection, v.page, v.world(self.pointer));
            self.update_hover();
            match self.hovered {
                Some(id) if !self.selection.contains(&id) => self.select_one(Some(id)),
                None if !inside => self.select_one(None),
                _ => {}
            }
        }
        let chords = self.keymaps.get(&panel).map(|m| commands::keymap(m)).unwrap_or_default();
        let items: Vec<_> = menu
            .split_whitespace()
            .map(|word| {
                let c = commands::find(word)?;
                let why = self.available(c.id).err().unwrap_or_default();
                let chord = chords.iter().find(|(_, id)| *id == c.id).map_or("", |(k, _)| k);
                let clip = match c.clip {
                    Clip::None => "none",
                    Clip::Write => "write",
                    Clip::Read => "read",
                };
                let runs = match c.runs {
                    Runs::Engine => "engine",
                    Runs::Shell => "shell",
                };
                Some(json!({"id":c.id,"label":c.label,"icon":c.icon,"chord":chord,
                    "enabled":why.is_empty(),"reason":why,"clip":clip,"runs":runs}))
            })
            .collect();
        self.host.emit(json!({"ty":"menu","panel":panel,"items":items}));
    }

    /// Keys on the selection. False when this key means nothing here.
    pub(super) fn select_key(&mut self, key: &str, m: u8) -> bool {
        let (shift, alt) = (m & 1 != 0, m & 4 != 0);
        let idle = self.gesture.is_none()
            && self.text.is_none()
            && self.crop.is_none()
            && self.points.is_none()
            && self.drawing.tool == Tool::Select;
        if matches!(key, "delete" | "backspace")
            && self.gesture.is_none()
            && !self.doc.writes_frozen()
            && let Some(edit) = &mut self.points
        {
            let ops = edit.delete(&self.doc);
            let label = if ops.len() == 1 { "delete point" } else { "delete points" };
            if !ops.is_empty() {
                self.commit("delete", step(label, ops));
            }
            self.changed = true;
            return true;
        }
        if !idle {
            return matches!(key, "delete" | "backspace" | "tab") || key.starts_with("arrow");
        }
        // Inside a list or a table, keys move among its items.
        if let &[id] = &self.selection[..]
            && (key.starts_with("arrow") || matches!(key, "tab" | "enter"))
            && self.navigate(id, key, shift, alt)
        {
            return true;
        }
        match key {
            "tab" => {
                if let Some(id) = self.selection.first().and_then(|&id| select::next(&self.doc, id, shift)) {
                    self.select_one(Some(id));
                }
            }
            "enter" if shift => self.climb(),
            "delete" | "backspace" => self.delete(),
            "arrowleft" | "arrowright" | "arrowup" | "arrowdown" => {
                let far = if shift { 10. } else { 1. };
                self.nudge(match key {
                    "arrowleft" => Vec2::new(-far, 0.),
                    "arrowright" => Vec2::new(far, 0.),
                    "arrowup" => Vec2::new(0., -far),
                    _ => Vec2::new(0., far),
                });
            }
            _ => return false,
        }
        true
    }

    fn navigate(&mut self, id: NodeId, key: &str, shift: bool, alt: bool) -> bool {
        let chain = contexts::chain_of(self.doc.tree(), id);
        if chain.is_empty() {
            return false;
        }
        let cells = |t| self.doc.table_grid(t).map(|g| g.cells.clone());
        let Some(action) = iron_document::interaction::key(&self.doc.resolver(), &chain, key, shift, alt, &cells) else {
            return false;
        };
        match action {
            KeyAction::Select(chain) => self.select_one(chain.last().copied()),
            KeyAction::Edit(chain) => {
                if let Some(&id) = chain.last() {
                    self.edit_text(id);
                }
            }
            KeyAction::Reorder { id, order } if !self.doc.writes_frozen() => {
                let label = select::label(self.doc.tree(), "reorder", &[id]);
                self.commit("reorder", step(label, vec![Op::Reorder { id, order }]));
            }
            KeyAction::AddRow(t) if !self.doc.writes_frozen() => {
                match table::edit_ops(&self.doc, t, "add_row", &[]) {
                    Ok((ops, label)) => {
                        // The new row's first cell.
                        let first = ops.iter().find_map(|o| match o {
                            Op::Create { id, ty, .. } if ty.name() == "text" => Some(*id),
                            _ => None,
                        });
                        if self.commit("add row", step(label, ops)) {
                            self.select_one(first);
                        }
                    }
                    Err(reason) => self.host.emit(json!({"ty":"commandFailed","id":"add row","reason":reason})),
                }
            }
            _ => {}
        }
        true
    }

    /// Edit a node's words from the keyboard, all of them selected.
    pub(super) fn edit_text(&mut self, id: NodeId) -> bool {
        if !text::editable(&self.doc, id) {
            return false;
        }
        let home = composition::composition_of(self.doc.tree(), id);
        let Some(panel) = self
            .views
            .iter()
            .filter(|v| !v.page.is_session() && Some(v.page) == home)
            .max_by_key(|v| v.contains(self.pointer))
            .map(|v| v.id.clone())
        else {
            return false;
        };
        self.begin_text(panel, id, Affine::IDENTITY, None, None)
    }

    fn delete(&mut self) {
        if self.doc.writes_frozen() || self.selection.is_empty() {
            return;
        }
        let tree = self.doc.tree();
        let mut ops = Vec::new();
        for id in select::outermost(tree, &self.selection) {
            // The node, or what it stands for (a schematic's part and wires).
            let chain = contexts::chain_of(tree, id);
            let subject =
                !chain.is_empty() && self.doc.resolver().values(&chain, chain.len() - 1).is(Field::DELETE, "subject");
            let more = if subject {
                iron_document::parts::delete_subject_ops(tree, id)
            } else {
                vec![Op::Delete { id }]
            };
            for op in more {
                if !ops.contains(&op) {
                    ops.push(op);
                }
            }
        }
        let label = select::label(tree, "delete", &self.selection);
        if !ops.is_empty() && self.commit("delete", step(label, ops)) {
            self.select(vec![]);
        }
    }

    fn nudge(&mut self, by: Vec2) {
        let ids = self.movers(None);
        if self.doc.writes_frozen() || ids.is_empty() {
            return;
        }
        // Nothing is keyed where moving a piece is not an edit to a value.
        let unkeyed = self.active_view().is_some_and(|v| v.policy.is(Field::ANIMATE_KEYS, "off"));
        self.doc.begin_gesture(&ids);
        if unkeyed {
            self.doc.unkeyed_gesture();
        }
        let label = select::label(self.doc.tree(), "nudge", &ids);
        let grabs: Vec<_> = ids
            .iter()
            .map(|&id| (self.doc.begin_drag(id, [0., 0.]), self.doc.world_affine(id).apply([0., 0.])))
            .collect();
        for (h, [x, y]) in &grabs {
            self.doc.drag_to(h, [x + by.x, y + by.y]);
        }
        for (h, _) in &grabs {
            self.doc.end_drag(h);
        }
        if let Some(Err(e)) = self.doc.commit_gesture(label, Actor::Human, crate::host::timestamp()) {
            self.host.emit(json!({"ty":"commandFailed","id":"nudge","reason":format!("{e:?}")}));
        }
        self.changed = true;
    }

    /// The selected nodes a drag moves together, `lead` first: those on one
    /// page, free to move, and not already carried by another.
    pub(super) fn movers(&self, lead: Option<NodeId>) -> Vec<NodeId> {
        let tree = self.doc.tree();
        let mut ids = select::outermost(tree, &self.selection);
        let Some(first) = lead.filter(|l| ids.contains(l)).or(ids.first().copied()) else {
            return vec![];
        };
        let home = composition::composition_of(tree, first);
        ids.retain(|&id| {
            id != first && composition::composition_of(tree, id) == home && interaction::movable(&self.doc, id)
        });
        if interaction::movable(&self.doc, first) {
            ids.insert(0, first);
        }
        ids
    }

    /// Select what holds the selection, in the view being worked in.
    pub(super) fn climb(&mut self) {
        if self.leave() {
            return;
        }
        let page = self.active_view().map(|v| v.page);
        self.select(select::up(&self.doc, &self.selection, page));
    }

    /// Whether the pointer is inside the selection's box in a view.
    pub(super) fn in_selection(&self, v: &View) -> bool {
        select::inside(&self.doc, &self.boxes, &self.selection, v.page, v.world(self.pointer))
    }

    /// Paste a spreadsheet's cells into the selected table, or as a new one.
    pub(super) fn paste_cells(&mut self, text: &str) -> Result<Option<copy::Fragment>, String> {
        let rows = table::from_tsv(text);
        let tree = self.doc.tree();
        let into = self
            .selection
            .iter()
            .find_map(|&n| table::table_of(tree, n).map(|t| (t, (n != t).then_some(n))));
        let Some((t, cell)) = into else {
            return table::fragment(rows, [0., 0.]).map(Some);
        };
        let ops = table::paste_ops(&self.doc, t, cell, &rows)?;
        self.commit("paste", step("paste into table", ops));
        Ok(None)
    }
}

/// Boxes a grip can act on alone.
pub(super) fn lone(ids: &[NodeId]) -> Option<NodeId> {
    match ids {
        &[id] => Some(id),
        _ => None,
    }
}
