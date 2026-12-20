// Disposable coax control. One fixed camera, light rig, topology and finishes.
// Preserve node identity for the editor, remove mesh and pose components.
use super::*;
use crate::document_bridge::{MeshColor, Provenance};
use iron_document::NodeId;
use std::cell::Cell;

thread_local! {
    static TASK: Cell<&'static str> = const {Cell::new("")};
    static INDEX: RefCell<HashMap<NodeId,usize>> = RefCell::default();
    static SCENE: RefCell<Option<Frame>> = const {RefCell::new(None)};
}
pub fn set(task: &str) {
    assert!(!is("bridge"));
    TASK.set(
        [
            "",
            "recorded",
            "paused",
            "no_gpu",
            "bridge",
            "frozen",
            "calibrate",
            "alternate",
        ]
        .into_iter()
        .find(|x| *x == task)
        .unwrap(),
    );
}
pub fn is(task: &str) -> bool {
    TASK.get() == task
}
pub fn forced() -> bool {
    !is("")
}

pub(super) fn detach(world: &mut World, ids: Vec<(bool, Entity)>) {
    assert_eq!(ids.len(), 11);
    INDEX.with_borrow_mut(|index| {
        for (slot, (_, entity)) in ids.into_iter().enumerate() {
            let mut e = world.entity_mut(entity);
            let id = e.get::<Provenance>().unwrap().0;
            assert!(index.insert(id, slot).is_none());
            e.remove::<(
                Mesh3d,
                MeshMaterial3d<StandardMaterial>,
                MeshColor,
                Transform,
                GlobalTransform,
            )>();
            assert!(!e.contains::<Mesh3d>() && !e.contains::<Transform>());
            count("detached", 1);
        }
    });
}
pub(super) fn seed(frame: Frame) {
    SCENE.set(Some(frame));
}

pub fn patch(id: NodeId, values: impl FnOnce() -> (Mat4, [f32; 4])) -> bool {
    if !is("bridge") {
        return false;
    }
    let Some(i) = INDEX.with_borrow(|m| m.get(&id).copied()) else {
        return false;
    };
    let (model, c) = values();
    SCENE.with_borrow_mut(|scene| {
        let draw = &mut scene.as_mut().unwrap().draws[i];
        let obj = &mut draw.object;
        obj[..16].copy_from_slice(&model.to_cols_array());
        obj[16..32].copy_from_slice(&model.inverse().transpose().to_cols_array());
        let mut rgba = Color::srgba(c[0], c[1], c[2], c[3])
            .to_linear()
            .to_f32_array();
        if draw.double_sided && c[3] >= 1. {
            rgba[3] = 0.28;
        }
        assert_eq!(obj[35] < 1., rgba[3] < 1.);
        obj[32..36].copy_from_slice(&rgba);
        count("patched", 1);
    });
    true
}
pub(super) fn draw(p: &mut Probe) -> bool {
    SCENE.with_borrow(|scene| {
        let Some(frame) = scene else { return false };
        let _timer = Timer::new("coax forward");
        p.bytes += p.gpu.as_mut().unwrap().submit(frame, Cut::Full);
        p.draws += 1;
        true
    })
}

// Fixed serial dependency chain. Compare only within the separate calibration windows.
pub fn calibrate() {
    if !is("calibrate") {
        return;
    }
    let _timer = Timer::new("fixed work");
    let mut x = std::hint::black_box(42u32);
    for _ in 0..60000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
    }
    std::hint::black_box(x);
}

thread_local! {static SKIP:Cell<bool>=const {Cell::new(false)};}
pub fn alternate(start: bevy::platform::time::Instant) -> bool {
    if !is("alternate") {
        return false;
    }
    let skip = !SKIP.get();
    SKIP.set(skip);
    crate::perf::schedule_named(if skip { "main skip" } else { "main keep" }, start);
    skip
}
