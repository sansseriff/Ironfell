//! The shell owns system clipboard access. Only an Iron fragment enters the store.
use super::*;
use iron_document::copy::{self, Fragment, Placement};


/// Heap reserved per byte of a large SVG. More did not import a 14 MB map faster.
const HEAP_PER_BYTE: usize = 16;

impl Editor {
    /// Put the selection on the clipboard, and say what went there.
    pub(super) fn copy_shapes(&self) -> Option<String> {
        let text = match copy::fragment(&self.doc, &self.selection, &self.instance) {
            Ok(fragment) => fragment.to_text(),
            Err(reason) => {
                self.host.emit(json!({"ty":"commandFailed","id":"copy","reason":reason}));
                String::new()
            }
        };
        self.host.emit(json!({"ty":"clipboard","text":text}));
        (!text.is_empty()).then_some(text)
    }

    pub(super) fn paste_shapes(&mut self, text: &str, at: Option<(f32, f32)>) {
        if let Some((x, y)) = at
            && text.starts_with("{\"iron_image\":")
        {
            let result = (|| -> Result<NodeId, String> {
                if self.doc.active_gesture().is_some() {
                    return Err("Finish editing before placing an image".into());
                }
                let data: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
                let hash = data["hash"].as_str().ok_or("Missing hash")?;
                let size = self.photos.get(hash).ok_or("Image unavailable")?.size;
                let p = Point::new(x as f64 * self.dpr, y as f64 * self.dpr);
                let v = self
                    .views
                    .iter()
                    .find(|v| v.contains(p))
                    .ok_or("Drop on a 2D view")?;
                photos::place(
                    &mut self.doc,
                    v,
                    p,
                    hash,
                    data["name"].as_str().unwrap_or("Image"),
                    size,
                )
            })();
            match result {
                Ok(id) => {
                    self.switch_tool(Tool::Select);
                    self.select_one(Some(id));
                    self.host.emit(json!({"ty":"scopeReady"}));
                }
                Err(reason) => self.host.emit(json!({"ty":"commandFailed","id":"paste","reason":reason})),
            }
            return;
        }
        let result = if iron_svg::is_svg_text(text) {
            self.import_svg(text, true, at).map(|_| ())
        } else if Fragment::is_fragment_text(text) {
            // The first paste of a cut moves it, so it keeps what it stands for.
            let moves = self.cut.as_deref() == Some(text);
            if moves {
                self.cut = None;
            }
            Fragment::from_text(text).and_then(|f| self.insert_fragment(f, at, moves, "Paste"))
        } else if text.contains('\t') {
            self.paste_cells(text).and_then(|cells| match cells {
                Some(f) => self.insert_fragment(f, at, false, "Paste table"),
                None => Ok(()),
            })
        } else if !text.trim().is_empty() {
            self.paste_view(at)
                .map(|(view, _)| iron_document::text::ink(&self.doc, view.page))
                .and_then(|ink| iron_document::text::fragment(text, [0., 0.], ink))
                .and_then(|f| self.insert_fragment(f, at, false, "Paste text"))
        } else {
            return;
        };
        if let Err(reason) = result {
            self.host.emit(json!({"ty":"commandFailed","id":"paste","reason":reason}));
        }
    }

    pub(super) fn import_svg(
        &mut self,
        text: &str,
        share: bool,
        at: Option<(f32, f32)>,
    ) -> Result<Value, String> {
        // The document, its drawing and the triangles take many times the text.
        if text.len() > 1 << 20 {
            super::heap::reserve(text.len().saturating_mul(HEAP_PER_BYTE).min(512 << 20));
        }
        let svg = iron_svg::import_with(text, share)?;
        self.insert_fragment(svg.fragment, at, false, "Import SVG")?;
        Ok(
            json!({"ok":true,"cuts":svg.cuts,"nodes":svg.nodes,"anchors":svg.anchors,"definitions":svg.definitions,"references":svg.references}),
        )
    }

    /// The 2D view a paste goes into, and where in it.
    fn paste_view(&self, at: Option<(f32, f32)>) -> Result<(&View, Point), String> {
        let pointer = at
            .map(|(x, y)| Point::new(x as f64 * self.dpr, y as f64 * self.dpr))
            .unwrap_or(self.pointer);
        let tree = self.doc.tree();
        let page = self.pasted_beside().and_then(|id| composition::composition_of(tree, id));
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
        Ok((view, pointer))
    }
    fn pasted_beside(&self) -> Option<NodeId> {
        self.selection.last().copied().filter(|n| !n.is_expanded())
    }

    fn insert_fragment(
        &mut self,
        fragment: Fragment,
        at: Option<(f32, f32)>,
        moves: bool,
        label: &str,
    ) -> Result<(), String> {
        if self.doc.writes_frozen() || self.gesture.is_some() || self.doc.active_gesture().is_some()
        {
            return Err("Cannot paste while read-only or dragging".into());
        }
        let (view, pointer) = self.paste_view(at)?;
        let tree = self.doc.tree();
        let selected = self.pasted_beside();
        let page = selected.and_then(|id| composition::composition_of(tree, id));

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
            share_entities: moves,
            ..Default::default()
        };
        let pasted = copy::paste(&self.doc, &fragment, &placement, &self.instance)?;
        crate::document::commit_human(&mut self.doc, label.into(), pasted.ops)?;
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
