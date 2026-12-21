//! The shell owns system clipboard access. Only an Iron fragment enters the store.
use super::*;
use iron_document::copy::{self, Fragment, Placement};
use kurbo::Rect;

impl Editor {
    pub(super) fn copy_shapes(&self) {
        let text = match copy::fragment(&self.doc, &self.selection, &self.instance) {
            Ok(fragment) => fragment.to_text(),
            Err(reason) => {
                emit(json!({"ty":"commandFailed","id":"copy","reason":reason}));
                String::new()
            }
        };
        emit(json!({"ty":"clipboard","text":text}));
    }

    pub(super) fn paste_shapes(&mut self, text: &str, at: Option<(f32, f32)>) {
        if !Fragment::is_fragment_text(text) {
            return;
        }
        if let Err(reason) = self.insert_fragment(text, at) {
            emit(json!({"ty":"commandFailed","id":"paste","reason":reason}));
        }
    }

    fn insert_fragment(&mut self, text: &str, at: Option<(f32, f32)>) -> Result<(), String> {
        if self.doc.writes_frozen() || self.gesture.is_some() || self.doc.active_gesture().is_some()
        {
            return Err("Cannot paste while read-only or dragging".into());
        }
        let fragment = Fragment::from_text(text)?;
        let pointer = at
            .map(|(x, y)| Point::new(x as f64 * self.dpr, y as f64 * self.dpr))
            .unwrap_or(self.pointer);
        let tree = self.doc.tree();
        let selected = self.selection.last().copied().filter(|n| !n.is_expanded());
        let page = selected.and_then(|id| composition::composition_of(tree, id));
        let views = self
            .views
            .iter()
            .filter(|v| !v.page.is_session() && composition::dims(tree, v.page) == Some(Dims::Two));
        let view = views
            .clone()
            .find(|v| v.contains(pointer))
            .or_else(|| views.clone().find(|v| Some(v.page) == page))
            .or_else(|| views.into_iter().next())
            .ok_or("No 2D view to paste into")?;

        let mut parent = view.page;
        let mut local = Affine::IDENTITY;
        if page != Some(view.page)
            && view.contains(pointer)
            && let Some(dest) = shapes::destination(&self.doc, view.page, view.world(pointer))
            && composition::dims(tree, dest.parent) == Some(Dims::Two)
            && !fragment.roots.iter().any(|&id| {
                fragment
                    .doc
                    .get::<iron_document::facet::Embed>(id)
                    .and_then(|e| e.source.constant())
                    .and_then(|v| v.as_ref())
                    == Some(dest.parent)
            })
        {
            parent = dest.parent;
            local = dest.local;
        }
        if page == Some(parent)
            && let Some(sibling) = selected.and_then(|id| tree.live(id)).and_then(|n| n.parent)
        {
            parent = sibling;
        }
        let offset = paste_offset(&fragment, view, local, at.map(|_| pointer));
        let placement = Placement {
            parent: Some(parent),
            offset,
            ..Default::default()
        };
        let pasted = copy::paste(&self.doc, &fragment, &placement, &self.instance)?;
        crate::document::commit_human(&mut self.doc, "paste".into(), pasted.ops)?;
        self.selection = pasted.roots;
        self.changed = true;
        let selected: Vec<_> = self
            .selection
            .iter()
            .map(|&id| (id, Default::default()))
            .collect();
        self.doc
            .set_selection(&selected)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

// Keep visible originals in place. Centre offscreen copies or align Paste Here to the pointer.
fn paste_offset(fragment: &Fragment, view: &View, local: Affine, at: Option<Point>) -> [f64; 2] {
    let shown = (local * view.transform.inverse()).transform_rect_bbox(Rect::new(
        0.,
        0.,
        view.rect[2] as f64,
        view.rect[3] as f64,
    ));
    let mut bounds: Option<Rect> = None;
    for &id in &fragment.roots {
        let Some(t) = fragment
            .doc
            .facet(id, iron_document::FacetKind::Transform2d)
        else {
            continue;
        };
        let n = |key: &str| t.get(key)?.constant()?.as_f64();
        let (Some(x), Some(y)) = (n("x"), n("y")) else {
            continue;
        };
        let [x, y] = fragment
            .parent_world
            .get(&id)
            .map_or([x, y], |a| a.apply([x, y]));
        let p = Point::new(x, y);
        if at.is_none() && shown.contains(p) {
            return [0., 0.];
        }
        bounds = Some(bounds.map_or(Rect::from_points(p, p), |r| r.union_pt(p)));
    }
    let Some(b) = bounds else { return [0., 0.] };
    let delta = match at {
        Some(p) => local * view.world(p) - b.origin(),
        None => shown.center() - b.center(),
    };
    [delta.x, delta.y]
}
