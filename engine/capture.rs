//! Pictures of a composition for the agent, independent of any panel. A
//! request observes its page, waits for the content to settle, paints it into
//! its own target and reads that back without blocking the worker.
use super::*;
use crate::picture::{self, Crop, Frame, encode};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const MAX_PENDING: usize = 4;
/// Ticks the framing must hold still before the pixels are drawn.
const SETTLE_TICKS: u32 = 2;
/// Ticks to wait for a layout glide or a model before drawing anyway.
const WAIT_TICKS: u32 = 120;
/// A finished picture nobody collected is dropped after this long, ms.
const RESULT_TTL: f64 = 30_000.;

#[derive(Default)]
pub struct Captures {
    next: u64,
    list: BTreeMap<u64, Capture>,
}
impl Captures {
    pub fn waiting(&self) -> bool {
        self.list
            .values()
            .any(|c| matches!(c.state, State::Settling { .. }))
    }
}

struct Capture {
    source: NodeId,
    camera: Option<NodeId>,
    three: bool,
    crop: Crop,
    panel: Option<String>,
    instance: String,
    observers: Vec<iron_document::ObserverId>,
    started: f64,
    state: State,
}
enum State {
    Settling {
        ticks: u32,
        still: u32,
        frame: Option<Frame>,
    },
    Reading {
        buffer: Buffer,
        /// 0 while mapping, 1 mapped, 2 failed.
        mapped: Arc<AtomicU8>,
        size: glam::UVec2,
        background: [u8; 3],
        frame: Value,
    },
    Done(Value),
}

impl Editor {
    pub(super) fn picture(
        &mut self,
        source: &str,
        region: Option<Vec<f64>>,
        density: Option<f64>,
        panel: Option<String>,
    ) -> Result<u64, String> {
        let (id, camera, three) = picture::target(self.doc.tree(), source)?;
        if three && (region.is_some() || density.is_some() || panel.is_some()) {
            return Err("region, density and panel frame 2D compositions; a 3D picture is its camera's whole view".into());
        }
        let crop = match &panel {
            Some(_) if region.is_some() => return Err("pass region or panel, not both".into()),
            Some(name) => {
                let view = self
                    .views
                    .iter()
                    .find(|v| v.id == *name)
                    .ok_or_else(|| format!("no panel named {name}"))?;
                if view.page != id {
                    return Err(format!("panel {name} does not show {id} as a 2D view"));
                }
                Crop::panel(view.transform, [view.rect[2], view.rect[3]], density)?
            }
            None => Crop::new(region, density)?,
        };
        let now = now_ms();
        let stale: Vec<_> = self
            .captures
            .list
            .iter()
            .filter(|(_, c)| c.instance != self.instance || now - c.started > RESULT_TTL)
            .map(|(&t, _)| t)
            .collect();
        for ticket in stale {
            self.drop_capture(ticket);
        }
        let busy = self
            .captures
            .list
            .values()
            .filter(|c| !matches!(c.state, State::Done(_)))
            .count();
        if busy >= MAX_PENDING {
            return Err("too many pending pictures".into());
        }
        let shown = composition::shown(self.doc.tree(), &[id]);
        let observers = shown
            .into_iter()
            .map(|composition| {
                self.doc.observe(Interest::Region {
                    composition,
                    rect: [-1e9, -1e9, 2e9, 2e9],
                    zoom: 1.,
                })
            })
            .collect();
        self.captures.next += 1;
        self.captures.list.insert(
            self.captures.next,
            Capture {
                source: id,
                camera,
                three,
                crop,
                panel,
                instance: self.instance.clone(),
                observers,
                started: now,
                state: State::Settling {
                    ticks: 0,
                    still: 0,
                    frame: None,
                },
            },
        );
        Ok(self.captures.next)
    }

    pub(super) fn cancel_captures(&mut self) {
        while let Some(&ticket) = self.captures.list.keys().next() {
            self.drop_capture(ticket);
        }
    }

    /// A replaced store owns different observers, so only release our own.
    fn drop_capture(&mut self, ticket: u64) {
        if let Some(c) = self.captures.list.remove(&ticket)
            && c.instance == self.instance
        {
            for o in c.observers {
                self.doc.unobserve(o);
            }
        }
    }

    pub(super) fn picture_poll(&mut self, ticket: u64, cancel: bool) -> Value {
        // On native, mapping callbacks require a device poll even when
        // nothing else needs to be drawn.
        if let Some(gpu) = &self.gpu { gpu.poll(); }
        let Some(c) = self.captures.list.get_mut(&ticket) else {
            return json!({"ok":false,"error":"picture ticket expired"});
        };
        if c.instance != self.instance {
            c.state =
                State::Done(json!({"ok":false,"error":"the document was replaced during capture"}));
        }
        if let State::Reading {
            buffer,
            mapped,
            size,
            background,
            frame,
        } = &c.state
            && mapped.load(Ordering::Acquire) != 0
        {
            let result = if mapped.load(Ordering::Acquire) == 1 {
                let stride = (size.x as usize * 4).next_multiple_of(256);
                buffer
                    .slice(..)
                    .get_mapped_range()
                    .map_err(|e| e.to_string())
                    .and_then(|data| encode(&data, *size, stride, !c.three, *background))
            } else {
                Err("the GPU could not return the picture".into())
            };
            c.state = State::Done(match result {
                Ok((data, pixels)) => json!({"ok":true,"node":c.source,"frame":frame,"pixels":pixels.json(),
                    "image":{"name":format!("{} composition",c.source),"mediaType":"image/png","data":data}}),
                Err(error) => json!({"ok":false,"error":error}),
            });
        }
        let reply = match &c.state {
            State::Done(v) => Some(v.clone()),
            _ => None,
        };
        if cancel || reply.is_some() {
            self.drop_capture(ticket);
        }
        reply.unwrap_or_else(|| json!({"pending":true}))
    }

    /// Once a tick, after the document settled and the panels drew.
    pub(super) fn advance_captures(&mut self) {
        if !self.captures.waiting() {
            return;
        }
        let mut scene = None;
        let busy = self.doc.gliding() || !self.doc.pending_queries().is_empty();
        let Some(gpu) = &mut self.gpu else { return };
        for c in self.captures.list.values_mut() {
            let State::Settling {
                ticks,
                still,
                frame,
            } = &mut c.state
            else {
                continue;
            };
            if c.instance != self.instance || !self.doc.tree().is_live(c.source) {
                c.state =
                    State::Done(json!({"ok":false,"error":"the composition no longer exists"}));
                continue;
            }
            *ticks += 1;
            let next = if c.three {
                None
            } else {
                let scene = scene.get_or_insert_with(|| {
                    let mut s = iron_spatial::Scene::default();
                    s.update(&self.doc, Default::default());
                    s
                });
                match Frame::new(scene.content_bounds(c.source), c.crop) {
                    Ok(f) => Some(f),
                    Err(error) => {
                        c.state = State::Done(json!({"ok":false,"error":error}));
                        continue;
                    }
                }
            };
            let moving = next != *frame || (busy && *ticks < WAIT_TICKS);
            *still = if moving { 0 } else { *still + 1 };
            *frame = next;
            if *still < SETTLE_TICKS && *ticks < 2 * WAIT_TICKS {
                continue;
            }
            let size = next.map_or(picture::VIEW_3D, |f| f.size);
            let view = View {
                id: String::new(),
                page: c.source,
                rect: [0, 0, size.x, size.y],
                transform: next.map_or(Affine::IDENTITY, |f| f.affine()),
                orbit: [0.; 2],
                plane: None,
                region: Default::default(),
                through: None,
                covered: false,
                dpr: 1.,
                policy: Values::default(),
                rest: Default::default(),
                fit: Fit::No,
            };
            let mut json = match next {
                Some(f) => f.json(c.source),
                None => json!({"dims":"3d","composition":c.source,"pixel":"corner","camera":c.camera,"size":[size.x,size.y]}),
            };
            if let Some(panel) = &c.panel {
                json["panel"] = panel.as_str().into();
            }
            let (buffer, background) = gpu.picture(&mut self.photos, &self.doc, &view, c.camera);
            let mapped = Arc::new(AtomicU8::new(0));
            let done = mapped.clone();
            buffer.slice(..).map_async(MapMode::Read, move |r| {
                done.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release);
            });
            c.state = State::Reading {
                buffer,
                mapped,
                size,
                background,
                frame: json,
            };
        }
    }
}
