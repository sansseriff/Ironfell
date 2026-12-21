//! Shared 2D SDK inspection and layout checks.
pub fn scene_views(
    store: &iron_document::Store,
    scene: Option<&crate::Scene>,
    include_items: bool,
    model_id: Option<String>,
) -> String {
    use iron_document::{
        composition::composition_of, handle::scene_model_of, query::to_plain, scenes::scene_sources,
    };
    use serde_json::json;
    let target = match model_id.map(|m| m.parse::<iron_document::NodeId>()) {
        Some(Ok(m)) => Some(m),
        Some(Err(_)) => return "[]".into(),
        None => None,
    };
    let (doc, reactive) = (store.tree(), store.reactive());
    let group_ty = iron_document::TypeId::lookup("group").expect("registered");
    let path = "item.value".parse().unwrap();
    let mut views = vec![];
    // Only repeats can draw a scene: the facet index, not every node and
    // every drawn item in the document.
    for group in doc.nodes_with(iron_document::facet::FacetKind::Repeat) {
        if group.is_session() || group.is_item_scope() || doc.ty_of(group) != Some(group_ty) {
            continue;
        }
        let Some(models) = scene_sources(doc, reactive, group) else {
            continue;
        };
        if target.is_some_and(|m| !models.contains(&m)) {
            continue;
        }
        let Some(page) = composition_of(doc, group) else {
            continue;
        };
        let mut items = vec![];
        if include_items {
            for &id in doc.children(group).iter().filter(|id| id.is_item_scope()) {
                if let Some(value) = store.resolved(id, path) {
                    // Scene inspection needs labels and affordances, never the geometry columns.
                    let text = |key| value.field(key).and_then(iron_document::Value::as_str);
                    let metadata = |key| value.field(key).map(to_plain);
                    let drag = metadata("drag").is_some_and(|d| !d.is_null() && d != false);
                    let bounds = scene
                        .and_then(|s| s.bounds(id))
                        .map(|b| b.geometry)
                        .map_or(serde_json::Value::Null, |r| json!([r.x0, r.y0, r.x1, r.y1]));
                    items.push(json!({"id": id, "key": text("key").or_else(|| text("id")).unwrap_or_default(), "kind": text("kind").unwrap_or("item"), "name": metadata("name"),
                        "meta": metadata("meta"), "bounds": bounds, "drag": drag}));
                }
            }
        }
        views.push(json!({"group": group, "model": scene_model_of(doc, reactive, group), "models": models, "composition": page, "items": items}));
    }
    json!(views).to_string()
}
pub fn query_2d(
    store: &iron_document::Store,
    scene: &crate::Scene,
    comp: iron_document::NodeId,
    q: &serde_json::Value,
) -> String {
    let err_json = |error: &str| serde_json::json!({"ok":false,"error":error}).to_string();
    let nums = |k: &str| {
        q.get(k)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>())
    };
    let roots: Vec<_> = store.tree().children(comp).iter().copied().collect();
    if let Some(view) = nums("report").filter(|v| v.len() == 2) {
        return layout_report(
            store,
            scene,
            &roots,
            kurbo::Rect::new(0.0, 0.0, view[0], view[1]),
        )
        .to_string();
    }
    let (point, rect, radius) = match (nums("rect"), nums("point")) {
        (Some(r), _) if r.len() == 4 => (None, kurbo::Rect::new(r[0], r[1], r[2], r[3]), None),
        (_, Some(p)) if p.len() == 2 => {
            let r = q
                .get("radius")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .max(0.0);
            let pt = kurbo::Point::new(p[0], p[1]);
            if r > 0.0 {
                (
                    None,
                    kurbo::Rect::new(p[0] - r, p[1] - r, p[0] + r, p[1] + r),
                    Some((pt, r)),
                )
            } else {
                (Some(pt), kurbo::Rect::from_points(pt, pt), None)
            }
        }
        _ => return err_json("rect is [x0, y0, x1, y1]; point is [x, y]"),
    };
    let hits: Vec<serde_json::Value> = scene
        .candidates(&roots, point, rect)
        .into_iter()
        .filter_map(|h| Some((h, scene.bounds(h)?.geometry)))
        .filter(|(_, b)| {
            radius.is_none_or(|(p, r)| {
                let dx = (b.x0 - p.x).max(0.0).max(p.x - b.x1);
                let dy = (b.y0 - p.y).max(0.0).max(p.y - b.y1);
                dx * dx + dy * dy <= r * r
            })
        })
        .map(|(h, b)| {
            let mut hit =
                serde_json::json!({"id": h.to_string(), "bounds": [b.x0, b.y0, b.x1, b.y1]});
            if h.is_expanded() {
                use iron_document::agent_api::{OwnerDto, owners};
                if let Some(item) = owners(store.tree(), store.reactive(), h)
                    .into_iter()
                    .find_map(|o| match o {
                        OwnerDto::Item { models, item, .. } if !models.is_empty() => Some(item),
                        _ => None,
                    })
                {
                    hit["sceneItem"] = item.into();
                }
            }
            hit
        })
        .collect();
    serde_json::Value::Array(hits).to_string()
}
/// What a page's layout gets wrong, from the spatial index (bitter-lesson
/// `BL-16`), for the agent after each commit: texts that overlap, texts
/// running past their container, what runs past the view's edge, and the
/// largest empty part of the view.
fn layout_report(
    store: &iron_document::Store,
    scene: &crate::Scene,
    roots: &[iron_document::NodeId],
    view: kurbo::Rect,
) -> serde_json::Value {
    use iron_document::facet::FacetKind;
    use kurbo::Shape;
    use serde_json::json;
    let doc = store.tree();
    let num = |id: iron_document::NodeId, leaf: &str, d: f64| {
        store
            .resolved(id, leaf.parse().expect("declared"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(d)
    };
    let word = |id: iron_document::NodeId, leaf: &str| {
        store
            .resolved(id, leaf.parse().expect("declared"))
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    let world_of = |id: iron_document::NodeId| {
        scene
            .world_affine(id)
            .unwrap_or_else(|| kurbo::Affine::new(store.world_affine(id).0))
    };
    let clip_of = |id: iron_document::NodeId| -> Option<kurbo::Rect> {
        let mut clip: Option<kurbo::Rect> = None;
        let mut at = doc.parent_of(id);
        while let Some(anc) = at {
            if let Some(f) = iron_document::appearance::ClipFrame::read(store, anc) {
                let r = world_of(anc).transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, f.w, f.h));
                clip = Some(match clip {
                    Some(c) => c.intersect(r),
                    None => r,
                });
            }
            at = doc.parent_of(anc);
        }
        clip
    };
    let text_ink = |id: iron_document::NodeId| -> Option<kurbo::Rect> {
        if num(id, "appearance.opacity", 1.0) <= 0.01 || num(id, "fill.opacity", 1.0) <= 0.01 {
            return None;
        }
        let m = iron_document::text::measure(store, id);
        let local = if !m.layout.outline.elements().is_empty() {
            m.layout.outline.bounding_box() + m.offset
        } else {
            let runs = m.layout.run_placements();
            if runs.is_empty() {
                return None;
            }
            let x0 = runs.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
            let x1 = runs
                .iter()
                .map(|r| r.x + r.advance)
                .fold(f64::NEG_INFINITY, f64::max);
            kurbo::Rect::new(x0, 0.0, x1, m.layout.height) + m.offset
        };
        let r = world_of(id).transform_rect_bbox(local);
        (r.width() > 0.5 && r.height() > 0.5).then_some(r)
    };
    let content = |id: iron_document::NodeId| {
        store
            .resolved(id, "text.content".parse().expect("declared"))
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    let mut all = Vec::new();
    let mut texts: Vec<(iron_document::NodeId, kurbo::Rect, kurbo::Rect)> = Vec::new();
    for h in scene.candidates(roots, None, kurbo::Rect::new(-1e7, -1e7, 1e7, 1e7)) {
        let Some(b) = scene.bounds(h).map(|x| x.geometry) else {
            continue;
        };
        let clip = clip_of(h);
        let is_text = doc.ty_of(h).is_some_and(|t| t.name() == "text");
        let base = if is_text {
            if content(h).trim().is_empty() {
                continue;
            }
            let Some(ink) = text_ink(h) else { continue };
            let vis = match clip {
                Some(c) => ink.intersect(c),
                None => ink,
            };
            texts.push((h, ink, vis));
            ink
        } else {
            b
        };
        let vis = match clip {
            Some(c) => base.intersect(c),
            None => base,
        };
        if vis.width() > 0.5 && vis.height() > 0.5 {
            all.push((h, vis));
        }
    }
    let r1 = |x: f64| (x * 10.0).round() / 10.0;
    let rect = |b: kurbo::Rect| json!([r1(b.x0), r1(b.y0), r1(b.x1), r1(b.y1)]);
    // Texts overlapping by a fifth of the smaller or more: a sweep along x.
    let mut by_x: Vec<(iron_document::NodeId, kurbo::Rect)> = texts
        .iter()
        .filter(|(_, _, v)| v.width() > 0.5 && v.height() > 0.5)
        .map(|(id, _, v)| (*id, *v))
        .collect();
    by_x.sort_by(|a, b| a.1.x0.total_cmp(&b.1.x0));
    let mut overlaps = Vec::new();
    let mut count = 0;
    for (i, (a, ab)) in by_x.iter().enumerate() {
        for (b, bb) in by_x[i + 1..].iter().take_while(|(_, bb)| bb.x0 < ab.x1) {
            let meet = ab.intersect(*bb);
            if meet.width() <= 0.0
                || meet.height() <= 0.0
                || meet.area() < 0.2 * ab.area().min(bb.area())
            {
                continue;
            }
            count += 1;
            if overlaps.len() < 12 {
                overlaps.push(json!({ "texts": [content(*a), content(*b)], "ids": [a.to_string(), b.to_string()], "at": rect(meet) }));
            }
        }
    }
    // Texts running past their container: a clip frame, a placed part's box, or a fixed-size layout group.
    let mut clipped = Vec::new();
    let mut clipped_count = 0;
    for &(id, ink, _) in &texts {
        let mut at = doc.parent_of(id);
        while let Some(anc) = at {
            let ty = doc.ty_of(anc).map_or("", |t| t.name());
            if ty == "composition" {
                break;
            }
            let bounds = if let Some(f) = iron_document::appearance::ClipFrame::read(store, anc) {
                Some((
                    world_of(anc).transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, f.w, f.h)),
                    true,
                    true,
                    false,
                ))
            } else if ty == "use" && doc.has(anc, FacetKind::Size) {
                let (w, h) = (num(anc, "size.w", 0.0), num(anc, "size.h", 0.0));
                (w > 0.5 || h > 0.5).then(|| {
                    (
                        world_of(anc).transform_rect_bbox(kurbo::Rect::new(
                            0.0,
                            0.0,
                            w.max(1.0),
                            h.max(1.0),
                        )),
                        w > 0.5,
                        h > 0.5,
                        w > 0.5 && h > 0.5,
                    )
                })
            } else if ty == "group" && doc.has(anc, FacetKind::Layout) {
                let (fw, fh) = (
                    word(anc, "layout.sizing_w") == "fixed",
                    word(anc, "layout.sizing_h") == "fixed",
                );
                let (w, h) = (num(anc, "size.w", 0.0), num(anc, "size.h", 0.0));
                ((fw && w > 0.5) || (fh && h > 0.5)).then(|| {
                    (
                        world_of(anc).transform_rect_bbox(kurbo::Rect::new(
                            0.0,
                            0.0,
                            w.max(1.0),
                            h.max(1.0),
                        )),
                        fw,
                        fh,
                        false,
                    )
                })
            } else {
                None
            };
            if let Some((cb, chk_x, chk_y, must_meet)) = bounds {
                let meets = !must_meet || {
                    let m = ink.intersect(cb);
                    m.width() > 0.0 && m.height() > 0.0
                };
                if meets {
                    let sides = [
                        (chk_x, "left", cb.x0 - ink.x0),
                        (chk_x, "right", ink.x1 - cb.x1),
                        (chk_y, "top", cb.y0 - ink.y0),
                        (chk_y, "bottom", ink.y1 - cb.y1),
                    ];
                    if let Some((_, side, by)) = sides
                        .into_iter()
                        .filter(|(on, _, d)| *on && *d > 2.0)
                        .max_by(|a, b| a.2.total_cmp(&b.2))
                    {
                        clipped_count += 1;
                        if clipped.len() < 12 {
                            clipped.push(json!({ "text": content(id), "id": id.to_string(), "container": anc.to_string(), "side": side, "by": r1(by) }));
                        }
                        break;
                    }
                }
            }
            at = doc.parent_of(anc);
        }
    }
    // Past the view: by side, the furthest reach and a few of what reaches it.
    let mut past = Vec::new();
    for (side, out) in [
        (
            "right",
            Box::new(|b: &kurbo::Rect| b.x1 - view.x1) as Box<dyn Fn(&kurbo::Rect) -> f64>,
        ),
        ("bottom", Box::new(|b: &kurbo::Rect| b.y1 - view.y1)),
        ("left", Box::new(|b: &kurbo::Rect| view.x0 - b.x0)),
        ("top", Box::new(|b: &kurbo::Rect| view.y0 - b.y0)),
    ] {
        let over: Vec<_> = all.iter().filter(|(_, b)| out(b) > 1.0).collect();
        if let Some(most) = over.iter().map(|(_, b)| out(b)).reduce(f64::max) {
            let examples: Vec<String> = over
                .iter()
                .take(4)
                .map(|(id, _)| match content(*id) {
                    t if !t.is_empty() => format!("{id} \"{t}\""),
                    _ => id.to_string(),
                })
                .collect();
            past.push(
                json!({ "side": side, "by": r1(most), "items": over.len(), "examples": examples }),
            );
        }
    }
    // The largest empty rectangle of a 32 × 20 grid over the view.
    let (cols, rows) = (32usize, 20usize);
    let (cw, ch) = (view.width() / cols as f64, view.height() / rows as f64);
    let mut full = vec![false; cols * rows];
    for (_, b) in &all {
        let c0 = ((b.x0 - view.x0) / cw).floor().max(0.0) as usize;
        let c1 = (((b.x1 - view.x0) / cw).ceil() as usize).min(cols);
        let r0 = ((b.y0 - view.y0) / ch).floor().max(0.0) as usize;
        let r1 = (((b.y1 - view.y0) / ch).ceil() as usize).min(rows);
        for r in r0..r1 {
            for c in c0..c1 {
                full[r * cols + c] = true;
            }
        }
    }
    let mut best = (0usize, kurbo::Rect::ZERO);
    let mut height = vec![0usize; cols];
    for r in 0..rows {
        for c in 0..cols {
            height[c] = if full[r * cols + c] { 0 } else { height[c] + 1 };
        }
        for c in 0..cols {
            let mut h = usize::MAX;
            for c2 in c..cols {
                h = h.min(height[c2]);
                if h == 0 {
                    break;
                }
                let area = h * (c2 - c + 1);
                if area > best.0 {
                    let (x0, y0) = (view.x0 + c as f64 * cw, view.y0 + (r + 1 - h) as f64 * ch);
                    best = (
                        area,
                        kurbo::Rect::new(
                            x0,
                            y0,
                            x0 + (c2 - c + 1) as f64 * cw,
                            view.y0 + (r + 1) as f64 * ch,
                        ),
                    );
                }
            }
        }
    }
    let share = best.0 as f64 / (cols * rows) as f64;
    json!({
        "view": rect(view),
        "overlappingTexts": overlaps, "overlapCount": count,
        "clippedTexts": clipped, "clippedCount": clipped_count,
        "pastEdge": past,
        "largestEmpty": (share >= 0.15).then(|| json!({ "rect": rect(best.1), "share": (share * 100.0).round() / 100.0 })),
    })
}
