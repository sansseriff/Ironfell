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

    /// Centre a node in every 2D view that draws it, directly or inside an
    /// embed. The zoom stays. Cameras are session state, so nothing is edited.
    pub(super) fn focus(&mut self, node: &str) -> Result<(), String> {
        let id: NodeId = node.parse().map_err(|_| format!("bad id {node:?}"))?;
        let home = composition::composition_of(self.doc.tree(), id)
            .ok_or_else(|| format!("{id} is not in a composition"))?;
        let Some(gpu) = &self.gpu else { return Ok(()) };
        for v in &mut self.views {
            let Some(r) = gpu.bounds(&self.doc, v.page, id, home) else {
                continue;
            };
            let middle = kurbo::Vec2::new(v.rect[2] as f64 / 2., v.rect[3] as f64 / 2.);
            let shift = middle - (v.transform * r.center()).to_vec2();
            v.transform = Affine::translate(shift) * v.transform;
            v.fit = Fit::No;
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
