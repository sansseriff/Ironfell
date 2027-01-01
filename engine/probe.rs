//! Links from HTML panels into the canvas: light a node wherever it is
//! pictured, bring it into view, and say what a view offers.
use super::*;

/// Every node that lights up for `picked`: each figure of its entity, what a
/// timeline segment's clip animates, and the segments that animate a node.
fn lit(doc: iron_document::Tree<'_>, picked: impl IntoIterator<Item = NodeId>) -> Vec<NodeId> {
    use iron_document::RelKind;
    let mut out = std::collections::BTreeSet::new();
    for node in picked {
        match composition::figure_of(doc, node) {
            Some((_, entity)) => out.extend(composition::figures_of(doc, entity)),
            None => {
                out.insert(node);
            }
        }
        for p in doc.relations_from(node).filter(|r| r.rel == RelKind::Projects) {
            out.extend(
                doc.relations_from(p.to)
                    .filter(|r| r.rel == RelKind::Animates && doc.is_live(r.to))
                    .map(|r| r.to),
            );
        }
        for a in doc.relations_to(node).filter(|r| r.rel == RelKind::Animates) {
            out.extend(
                doc.relations_to(a.from)
                    .filter(|r| r.rel == RelKind::Projects && doc.is_live(r.from))
                    .map(|r| r.from),
            );
        }
    }
    out.into_iter().collect()
}

impl Editor {
    /// `step`: its id; none: before the first.
    pub(super) fn narrative_go(&mut self, source: &str, step: &str, how: iron_document::reading::How) -> Result<Value, String> {
        self.changed = true;
        let text = iron_document::narrative::find(self.doc.tree(), source).ok_or_else(|| format!("no narrative {source:?}"))?;
        let id = Some(step).filter(|s| !s.is_empty()).map(|s| s.parse().map_err(|_| format!("{step:?} is no step"))).transpose()?;
        let (step, seconds) = self.doc.read_to(text, id, how)?;
        let at = self.doc.read_place(text).map(|(n, far)| json!({"n": n, "far": far}));
        let focus = step.as_ref().map(|s| s.focus.clone()).filter(|f| !f.is_empty());
        Ok(json!({"ok":true,"page":step.as_ref().and_then(|s| s.page).map(|p| p.to_string()),"focus":focus,"seconds":seconds,"at":at,"errors":step.map(|s| s.errors).unwrap_or_default()}))
    }

    pub(super) fn narrative_probe(&mut self, node: &str, action: &str) -> Value {
        let tree = self.doc.tree();
        let live: Vec<NodeId> = node
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .filter(|&n| tree.is_live(n))
            .collect();
        let found = !live.is_empty();
        match action {
            "hover" | "unhover" => self.probe = lit(tree, live),
            "mark" => self.marked = lit(tree, live),
            "select" => self.select_one(live.first().copied()),
            _ => return json!({"ok":false,"error":format!("unknown probe action {action:?}")}),
        }
        self.changed = true;
        json!({"ok": found || matches!(action, "unhover" | "mark")})
    }

    /// Bring nodes (ids, with spaces between) into sight in every 2D view that
    /// draws them, directly or inside an embed. A view that shows them all, and
    /// not small, stays as it is. Else they go to its middle, at its zoom if
    /// they fit and are not small, or large, up to their own size.
    /// Cameras are session state, so nothing is edited.
    pub(super) fn focus(&mut self, nodes: &str) -> Result<(), String> {
        let tree = self.doc.tree();
        let each = |n: &str| {
            let id: NodeId = n.parse().map_err(|_| format!("bad id {n:?}"))?;
            composition::composition_of(tree, id).map(|home| (id, home)).ok_or_else(|| format!("{id} is not in a composition"))
        };
        // One that is gone does not keep the others out of sight.
        let (ids, wrong): (Vec<_>, Vec<_>) = nodes.split_whitespace().map(each).partition(Result::is_ok);
        let ids: Vec<_> = ids.into_iter().flatten().collect();
        if ids.is_empty() && let Some(Err(e)) = wrong.into_iter().next() { return Err(e) }
        let Some(gpu) = &self.gpu else { return Ok(()) };
        for v in &mut self.views {
            // Its own box where it stands on this page: a shape that paints nothing has one too.
            let all = ids.iter().filter_map(|&(id, home)| (home == v.page).then(|| select::frame(&self.doc, &self.boxes, &[id], v.page)).flatten().or_else(|| gpu.bounds(&self.doc, v.page, id, home)));
            let Some(r) = all.reduce(|a, b| a.union(b)) else { continue };
            // Where it is on its way to counts, not where it has got to.
            let at = if let Fit::Glide { to, .. } = v.fit { to } else { v.transform };
            let (w, h, now) = (v.rect[2] as f64, v.rect[3] as f64, at.as_coeffs()[0]);
            let fills = (r.width() * now / w).max(r.height() * now / h);
            let seen = at.inverse().transform_rect_bbox(kurbo::Rect::new(0., 0., w, h));
            if (0.6..=1.).contains(&fills) && ids.len() > 1 && seen.union(r) == seen { continue }
            let large = (0.9 * (w / r.width()).min(h / r.height())).min(v.dpr);
            let z = if (0.6..=0.96).contains(&fills) { now } else { large.max(ZOOM.0 * v.dpr) };
            let to = Affine::translate(kurbo::Vec2::new(w / 2., h / 2.) - r.center().to_vec2() * z) * Affine::scale(z);
            v.fit = Fit::Glide { from: v.transform, to, since: now_ms() };
        }
        self.changed = true;
        Ok(())
    }

    pub(super) fn view_context(&self, panel: &str) -> Result<Value, String> {
        let v = self
            .views
            .iter()
            .find(|v| v.id == panel)
            .ok_or_else(|| format!("no view {panel}"))?;
        let f = self.view_focus(v);
        Ok(
            json!({"ok":true,"world":f.world,"scope":f.scope,"states":f.states,"palette":v.policy.get(Field::PALETTE),
            "keys":v.policy.get(Field::KEYS),"text":self.doc.resolver().computed_view_markup(panel, &f)}),
        )
    }
}
