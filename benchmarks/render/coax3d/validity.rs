// Compare actual live scene and prepared phase state *after* the normal render.
// No input mutation. Only aggregate counts, a digest and dimensions leave the worker.
use super::{EmbedCam, ScreenRect, ViewImage};
use bevy::{
    camera::visibility::RenderLayers,
    core_pipeline::core_3d::{Opaque3d, Transparent3d},
    prelude::*,
    render::{
        render_phase::{ViewBinnedRenderPhases, ViewSortedRenderPhases},
        view::{ExtractedView, ViewDepthStencilTexture, ViewTarget, ViewUniformOffset},
    },
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/../benchmarks/render/coax3d/validity.js")]
extern "C" {
    fn startAudit();
    fn endFrame();
    fn readAudit() -> String;
}
#[derive(Default)]
struct Trace {
    old: BTreeMap<&'static str, u64>,
    counts: BTreeMap<String, u64>,
    transforms: BTreeMap<Entity, Mat4>,
    size: Value,
    digest: Option<String>,
}
thread_local! {
    static OMIT:Cell<bool>=const{Cell::new(false)};
    static TRACE:RefCell<Option<Trace>>=const{RefCell::new(None)};
}
pub fn control(action: Option<&str>) -> String {
    TRACE.with_borrow_mut(|t| {
        if matches!(action, Some("omit" | "normal")) {
            OMIT.set(action == Some("omit"));
            return "true".into();
        }
        if action == Some("start") {
            *t = Some(Trace::default());
            startAudit();
            return "true".into();
        }
        let t = t.as_ref().unwrap();
        let gpu = serde_json::from_str::<Value>(&readAudit()).unwrap();
        json!({"counts":t.counts,"cutawayHash":t.digest,"size":t.size,"gpu":gpu}).to_string()
    })
}
impl Trace {
    fn changed(&mut self, k: &'static str, v: impl Hash) -> bool {
        let mut h = DefaultHasher::new();
        v.hash(&mut h);
        let changed = self
            .old
            .insert(k, h.finish())
            .is_some_and(|x| x != h.finish());
        self.add(k, changed as usize);
        changed
    }
    fn add(&mut self, k: &str, n: usize) {
        *self.counts.entry(k.to_owned()).or_default() += n as u64;
    }
}
fn events<A: Asset>(w: &World, id: AssetId<A>) -> bool {
    w.resource::<Messages<AssetEvent<A>>>()
        .iter_current_update_messages()
        .any(|e| e.is_modified(id) || e.is_added(id) || e.is_removed(id))
}
fn bits(m: Mat4) -> [u32; 16] {
    m.to_cols_array().map(f32::to_bits)
}
pub fn observe(main: &mut World, render: &mut World) {
    TRACE.with_borrow_mut(|slot| {
        let Some(t) = slot else { return };
        sample(t, main, render);
    });
}
fn sample(t: &mut Trace, main: &mut World, render: &mut World) {
    let (camera, cam, pose, layers, image, rect) = main
        .query_filtered::<(
            Entity,
            &Camera,
            &GlobalTransform,
            &RenderLayers,
            &ViewImage,
            &ScreenRect,
        ), With<EmbedCam>>()
        .single(main)
        .expect("one coax embed");
    t.add("frames", 1);
    endFrame();
    if !cam.is_active {
        t.add("inactive", 1);
        return;
    }
    let layers = layers.clone();
    let mut invalid = t.changed(
        "camera",
        (bits(cam.clip_from_view()), bits(pose.to_matrix())),
    );
    invalid |= t.changed("target", (camera, image.image.id(), rect.size, rect.pos));
    let size = rect.size;
    let mut lights = main
        .query::<(Entity, &PointLight, &GlobalTransform)>()
        .iter(main)
        .map(|(e, l, x)| {
            (
                e,
                bits(x.to_matrix()),
                l.intensity.to_bits(),
                l.range.to_bits(),
                l.color.to_linear().to_f32_array().map(f32::to_bits),
                l.shadow_maps_enabled,
            )
        })
        .collect::<Vec<_>>();
    lights.sort_by_key(|x| x.0);
    invalid |= t.changed("lights", lights);
    let mut items = vec![];
    let mut poses = BTreeMap::new();
    let mut groups = [vec![], vec![]];
    let mut origins = [0; 2];
    let mut moved = 0;
    let mut mesh_events = 0;
    let mut material_events = 0;
    for (e, m, mat, x, l, v) in main
        .query::<(
            Entity,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            &GlobalTransform,
            &RenderLayers,
            &InheritedVisibility,
        )>()
        .iter(main)
    {
        if !v.get() || !l.intersects(&layers) {
            continue;
        }
        items.push((e, m.id(), mat.id()));
        let blend = matches!(
            main.resource::<Assets<StandardMaterial>>()
                .get(mat.id())
                .unwrap()
                .alpha_mode,
            AlphaMode::Blend
        );
        groups[blend as usize].push((e, m.id(), mat.id(), bits(x.to_matrix())));
        if let Some(p) = main.get::<crate::document_bridge::Provenance>(e) {
            if let Some((_, local)) = p.0.expanded_parts() {
                match local.to_string().as_str() {
                    "#S" => origins[1] += 1,
                    "#L" => origins[0] += 1,
                    _ => {}
                }
            }
        }
        poses.insert(e, x.to_matrix());
        moved += usize::from(
            t.transforms
                .get(&e)
                .is_some_and(|old| *old != x.to_matrix()),
        );
        mesh_events += usize::from(events(main, m.id()));
        material_events += usize::from(events(main, mat.id()));
    }
    items.sort_by_key(|x| x.0);
    t.transforms = poses;
    t.add("cutawayInstances", origins[0]);
    t.add("signalInstances", origins[1]);
    for g in &mut groups {
        g.sort_by_key(|x| x.0);
    }
    let opaque_changed = t.changed("opaqueInputs", &groups[0]);
    t.changed("blendInputs", &groups[1]);
    t.changed("entitySet", items.iter().map(|i| i.0).collect::<Vec<_>>());
    t.changed("meshHandles", items.iter().map(|i| i.1).collect::<Vec<_>>());
    t.changed(
        "materialHandles",
        items.iter().map(|i| i.2).collect::<Vec<_>>(),
    );
    t.add("instances", items.len());
    t.add("movingInstances", moved);
    t.add("motionFrames", usize::from(moved != 0));
    t.add("meshEventFrames", usize::from(mesh_events != 0));
    t.add("materialEventFrames", usize::from(material_events != 0));
    let scene_changed = t.changed("membershipOrAssets", items);
    let (_, view, target, depth, offset) = render
        .query::<(
            Entity,
            &ExtractedView,
            &ViewTarget,
            &ViewDepthStencilTexture,
            &ViewUniformOffset,
        )>()
        .iter(render)
        .find(|(_, v, ..)| v.retained_view_entity.main_entity.id() == camera)
        .expect("rendered coax view");
    let key = view.retained_view_entity;
    t.size = json!({"embed":size.to_array(),"viewport":view.viewport.to_array(),"target":[target.main_texture().width(),target.main_texture().height()],"samples":target.main_texture().sample_count()});
    invalid |= t.changed(
        "attachments",
        (
            key,
            view.viewport,
            view.target_format,
            target.main_texture().id(),
            target.out_texture().map(|v| v.id()),
            depth.texture().id(),
            offset.offset,
        ),
    );
    let opaque = render
        .resource::<ViewBinnedRenderPhases<Opaque3d>>()
        .get(&key)
        .unwrap();
    let transparent = render
        .resource::<ViewSortedRenderPhases<Transparent3d>>()
        .get(&key)
        .unwrap();
    let bins = opaque
        .batchable_meshes
        .iter()
        .map(|(k, b)| (k, b.entities().keys().copied().collect::<Vec<_>>()))
        .collect::<Vec<_>>();
    t.add("opaqueBins", bins.len());
    t.add(
        "otherBins",
        opaque.multidrawable_meshes.len()
            + opaque.unbatchable_meshes.len()
            + opaque.non_mesh_items.len(),
    );
    invalid |= t.changed("opaqueKeys", bins);
    t.add(
        "opaqueInvalidation",
        usize::from(invalid || opaque_changed || mesh_events != 0),
    );
    invalid |= scene_changed || mesh_events != 0 || material_events != 0;
    let sorted = transparent
        .items
        .values()
        .map(|i| {
            (
                i.entity,
                i.pipeline,
                i.draw_function,
                i.batch_range.clone(),
                i.indexed,
            )
        })
        .collect::<Vec<_>>();
    t.add("transparentDraws", sorted.len());
    invalid |= t.changed("transparentOrderOrKeys", sorted);
    t.changed(
        "transparentOrder",
        transparent
            .items
            .values()
            .map(|i| i.entity)
            .collect::<Vec<_>>(),
    );
    t.changed(
        "changedSortDistance",
        transparent
            .items
            .values()
            .map(|i| i.distance.to_bits())
            .collect::<Vec<_>>(),
    );
    t.add("observedInvalidation", invalid as usize);
    t.add(
        "unchangedInputs",
        usize::from(!invalid && moved == 0 && t.counts["frames"] > 1),
    );
}

// Diagnostic lower-work control. Keep playback and the compositor running
// but deliberately leave the last embed texture on screen.
pub(super) fn omit_camera(w: &mut World) {
    if OMIT.get() {
        w.query_filtered::<&mut Camera, With<EmbedCam>>()
            .single_mut(w)
            .unwrap()
            .is_active = false;
    }
}
pub(crate) fn answer(id: iron_document::NodeId, payload: &Value) {
    TRACE.with_borrow_mut(|slot| {
        if let Some(t) = slot {
            let kind = match id.to_string().as_str() {
                "#J" => "cutaway",
                "#Q" => "signal",
                "#B" => "physics",
                _ => "other",
            };
            t.add(&format!("{kind}Answers"), 1);
            let data = serde_json::to_vec(payload).unwrap();
            t.add(&format!("{kind}JsonBytes"), data.len());
            if kind == "cutaway" {
                use sha2::{Digest, Sha256};
                t.digest = Some(format!(
                    "{:x}",
                    Sha256::digest(
                        serde_json::to_vec(payload.get("scene").expect("cutaway scene")).unwrap()
                    )
                ));
            }
        }
    })
}
