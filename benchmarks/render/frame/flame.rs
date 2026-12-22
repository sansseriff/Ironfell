// Compiled only into the disposable wasm32 Bevy ECS copy by instrument.py.
use bevy_platform::time::Instant;
use std::{cell::RefCell, collections::HashMap, string::String, vec::Vec};

#[derive(Default)]
struct Profile {
    enabled: bool,
    stack: Vec<usize>,
    nodes: Vec<(usize, String, usize, u64)>,
    ids: HashMap<usize, HashMap<String, usize>>,
    omit: Vec<String>,
    skipped: usize,
}
std::thread_local! {static DATA: RefCell<Profile> = RefCell::default();}
pub fn omit(name: &str) -> bool {
    DATA.with_borrow_mut(|p| {
        let skip = p.omit.iter().any(|s| name == s);
        p.skipped += skip as usize;
        skip
    })
}
pub fn control(enabled: bool, omit: Vec<String>) -> (Vec<(usize, String, usize, u64)>, usize) {
    DATA.with_borrow_mut(|p| {
        assert!(p.stack.is_empty());
        let old = core::mem::replace(
            p,
            Profile {
                enabled,
                omit,
                ..Default::default()
            },
        );
        (old.nodes, old.skipped)
    })
}
pub struct Span(Option<Instant>);
pub fn span(name: &str) -> Span {
    DATA.with_borrow_mut(|p| {
        if !p.enabled {
            return Span(None);
        }
        let parent = p.stack.last().copied().unwrap_or(0);
        let children = p.ids.entry(parent).or_default();
        let id = if let Some(&id) = children.get(name) {
            id
        } else {
            p.nodes.push((parent, String::from(name), 0, 0));
            children.insert(String::from(name), p.nodes.len());
            p.nodes.len()
        };
        p.stack.push(id);
        Span(Some(Instant::now()))
    })
}
impl Drop for Span {
    fn drop(&mut self) {
        if let Some(start) = self.0 {
            let ns = start.elapsed().as_nanos() as u64;
            DATA.with_borrow_mut(|p| {
                let id = p.stack.pop().unwrap();
                let row = &mut p.nodes[id - 1];
                row.2 += 1;
                row.3 += ns;
            })
        }
    }
}
