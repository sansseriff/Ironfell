//! Editing a text node on the canvas (plans/specs/text.md §7). The draft shows
//! through a preview, so bindings and bounds follow each keystroke, and one
//! transaction is written when the edit ends.
//!
//! Keystrokes never arrive as keys. The page mirrors the draft in a hidden
//! textarea (runtime/text_input.ts), so typing, IME, dead keys and the
//! clipboard are the browser's. It sends the whole text and selection back in
//! UTF-16 offsets, which are bytes here.
use crate::{View, tools::Overlay};
use iron_document::{
    Actor, GestureId, Leaf, LeafPath, NodeId, Op, Store, TransactionInput, Value, Version,
    contexts::{self, Field},
    text,
};
use iron_text::{Motion, RunStyle, StyleRun, runs};
use kurbo::{Affine, Line, Point, Shape};
use serde_json::{Value as Json, json};

pub struct TextEdit {
    pub panel: String,
    pub id: NodeId,
    /// The view's page to the node's own composition.
    into_page: Affine,
    gesture: GestureId,
    draft: String,
    runs: Vec<StyleRun>,
    before: (String, Vec<StyleRun>),
    anchor: usize,
    focus: usize,
    /// The node was made for this edit, by this transaction.
    created: Option<Version>,
    /// `affords.activate="edit"`: Enter commits instead of breaking the line.
    single_line: bool,
    /// The page's last message, echoed so it can drop answers to older ones.
    seq: u32,
}

pub enum End {
    Kept,
    /// A new text left empty is taken away again.
    Removed,
    Failed(String),
}

fn content() -> LeafPath {
    "text.content".parse().expect("declared leaf")
}
fn styled() -> LeafPath {
    "text.runs".parse().expect("declared leaf")
}

fn affords(doc: &Store, id: NodeId, field: Field, value: &str) -> bool {
    let chain = contexts::chain_of(doc.tree(), id);
    !chain.is_empty() && doc.resolver().get(&chain, chain.len() - 1, field) == value
}

/// Whether a node's words can be typed: editing it means its words, and they
/// are its own or bound so that typed words reach a source.
pub fn editable(doc: &Store, id: NodeId) -> bool {
    !doc.writes_frozen()
        && affords(doc, id, Field::EDIT, "text")
        && doc
            .tree()
            .leaf(id, content())
            .is_some_and(|s| s.expr().is_none() || !doc.handle(id, content()).is_locked())
        && doc.reactive().signal(Leaf { node: id, path: content() }).is_none()
}

/// Entering this node from its container starts its edit (a table's cell).
pub fn enters(doc: &Store, id: NodeId) -> bool {
    affords(doc, id, Field::ENTER, "edit")
}

/// The one-line entry a press on `hit` starts editing (`std:field`).
pub fn entry(doc: &Store, hit: NodeId) -> Option<NodeId> {
    contexts::chain_of(doc.tree(), hit)
        .into_iter()
        .rev()
        .find(|&id| affords(doc, id, Field::ACTIVATE, "edit") && editable(doc, id))
}

pub fn byte_of(s: &str, utf16: u32) -> usize {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16() as u32;
    }
    s.len()
}
pub fn utf16_of(s: &str, byte: usize) -> u32 {
    s[..byte.min(s.len())].chars().map(|c| c.len_utf16() as u32).sum()
}

impl TextEdit {
    /// Start editing `id`: the word at `at` (in the view's page) selected, or
    /// everything.
    pub fn begin(
        doc: &mut Store,
        panel: String,
        id: NodeId,
        into_page: Affine,
        at: Option<Point>,
        created: Option<Version>,
    ) -> Option<Self> {
        doc.pull_nodes(&[id]);
        if !editable(doc, id) {
            return None;
        }
        let draft = text::content(doc, id);
        let runs = text::runs(doc, id);
        let mut edit = Self {
            panel,
            id,
            into_page,
            gesture: doc.begin_gesture(&[id]),
            before: (draft.clone(), runs.clone()),
            anchor: 0,
            focus: draft.len(),
            draft,
            runs,
            created,
            single_line: affords(doc, id, Field::ACTIVATE, "edit"),
            seq: 0,
        };
        if let Some(at) = at {
            edit.press(doc, at, true, false);
        }
        Some(edit)
    }

    fn measure(&self, doc: &Store) -> text::Measured {
        text::measure_with(doc, self.id, &self.draft, &self.runs)
    }
    /// The node's space to the view's page.
    fn placed(&self, doc: &Store) -> Affine {
        self.into_page.inverse() * Affine::new(doc.world_affine(self.id).0)
    }

    /// Whether the text's box is under a point of the view's page.
    pub fn contains(&self, doc: &Store, at: Point) -> bool {
        self.measure(doc).frame.contains(self.placed(doc).inverse() * at)
    }

    /// Place the caret, or with `word` select the word there.
    pub fn press(&mut self, doc: &Store, at: Point, word: bool, extend: bool) {
        let m = self.measure(doc);
        let p = (self.placed(doc) * Affine::translate(m.offset)).inverse() * at;
        if word {
            (self.anchor, self.focus) = m.layout.word_at(p.x, p.y);
        } else {
            self.focus = m.layout.hit(p.x, p.y);
            if !extend {
                self.anchor = self.focus;
            }
        }
    }

    /// The page's textarea changed. True when Enter ended a one-line entry.
    pub fn replace(&mut self, doc: &mut Store, new: String, anchor: u32, focus: u32, seq: u32) -> bool {
        self.seq = seq;
        let entered = self.single_line && new.contains('\n');
        let new = if entered { new.replace('\n', "") } else { new };
        self.anchor = byte_of(&new, anchor);
        self.focus = byte_of(&new, focus);
        self.runs = runs::remap(&self.draft, &new, &self.runs);
        self.draft = new;
        self.show(doc);
        entered
    }

    pub fn motion(&mut self, doc: &Store, motion: &str, extend: bool) {
        let motion = match motion {
            "up" => Motion::Up,
            "down" => Motion::Down,
            "home" => Motion::LineStart,
            "end" => Motion::LineEnd,
            _ => return,
        };
        (self.anchor, self.focus) =
            self.measure(doc).layout.motion(self.anchor, self.focus, motion, extend);
    }

    fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.focus)..self.anchor.max(self.focus)
    }

    /// Style the selected characters. False when none are selected.
    pub fn style(&mut self, doc: &mut Store, patch: &RunStyle) -> bool {
        let r = self.range();
        if r.is_empty() {
            return false;
        }
        self.runs = runs::apply(&self.draft, &self.runs, r.start, r.end, patch);
        self.show(doc);
        true
    }
    /// The whole node took a style, so its parts lose their own.
    pub fn restyled(&mut self, doc: &mut Store, patch: &RunStyle) {
        self.runs = runs::clear(&self.draft, &self.runs, patch);
        self.show(doc);
    }

    /// `bold`, `italic`, `underline` or `strike` on the selection: on when any
    /// of it is off.
    pub fn toggle(&mut self, doc: &mut Store, what: &str) {
        let base = text::style(doc, self.id);
        let range = self.range();
        let is = |r: RunStyle| match what {
            "bold" => r.weight.unwrap_or(base.weight) >= 600.,
            "italic" => r.italic.unwrap_or(base.italic),
            "underline" => r.underline.unwrap_or(base.underline),
            _ => r.strike.unwrap_or(base.strike),
        };
        let on = !self.draft[range.clone()]
            .char_indices()
            .all(|(i, _)| is(runs::at(&self.runs, range.start + i)));
        let mut patch = RunStyle::default();
        match what {
            "bold" => patch.weight = Some(if on { 700. } else { 400. }),
            "italic" => patch.italic = Some(on),
            "underline" => patch.underline = Some(on),
            "strike" => patch.strike = Some(on),
            _ => return,
        }
        self.style(doc, &patch);
    }

    fn show(&self, doc: &mut Store) {
        if text::content(doc, self.id) != self.draft {
            doc.preview(self.id, content(), Value::Str(self.draft.clone()));
        }
        if text::runs(doc, self.id) != self.runs {
            doc.preview(self.id, styled(), Value::Str(runs::to_json(&self.runs)));
        }
    }

    /// What the page needs to mirror the edit. The caret is its top-left and
    /// height in window px, where an IME opens its candidates.
    pub fn event(&self, doc: &Store, v: &View) -> Json {
        let m = self.measure(doc);
        let c = (v.transform * self.placed(doc) * Affine::translate(m.offset))
            .transform_rect_bbox(m.layout.caret(self.focus));
        json!({"ty":"textEdit","active":true,"node":self.id,"text":self.draft,
            "anchor":utf16_of(&self.draft, self.anchor),"focus":utf16_of(&self.draft, self.focus),
            "caret":[(c.x0 + v.rect[0] as f64).round(),(c.y0 + v.rect[1] as f64).round(),c.height().round()],
            "seq":self.seq})
    }

    pub fn overlay(&self, doc: &Store, v: &View) -> Overlay {
        let m = self.measure(doc);
        let node = v.transform * self.placed(doc);
        let at = node * Affine::translate(m.offset);
        let mut o = Overlay {
            outline: node * m.frame.to_path(0.1),
            ..Default::default()
        };
        for r in m.layout.selection(self.anchor, self.focus) {
            o.highlight.extend(at * r.to_path(0.1));
        }
        if self.anchor == self.focus {
            let c = m.layout.caret(self.focus);
            o.caret = Some(Line::new(at * Point::new(c.x0, c.y0), at * Point::new(c.x0, c.y1)));
        }
        o
    }

    /// Write the draft as one transaction, or drop it.
    pub fn finish(self, doc: &mut Store, cancel: bool, ts: u64) -> End {
        let live = doc.tree().is_live(self.id);
        // Another gesture took over, or the node went away.
        if doc.active_gesture() != Some(self.gesture) || !live {
            if doc.active_gesture() == Some(self.gesture) {
                doc.cancel_gesture();
            }
            return if live { End::Kept } else { End::Removed };
        }
        if let Some(version) = self.created
            && (self.draft.is_empty() || cancel)
        {
            doc.cancel_gesture();
            if !doc.retract(version, ts) {
                // Something else was written since: remove it as its own step.
                let input = TransactionInput {
                    label: "remove empty text".into(),
                    actor: Actor::Human,
                    ts,
                    idempotency_key: None,
                    ops: vec![Op::Delete { id: self.id }],
                    exact: false,
                };
                if let Err(e) = doc.apply(input) {
                    return End::Failed(format!("{e:?}"));
                }
            }
            return End::Removed;
        }
        if cancel || self.before == (self.draft.clone(), self.runs.clone()) {
            doc.cancel_gesture();
            return End::Kept;
        }
        // Bound words write the source their binding reads.
        if doc.tree().leaf(self.id, content()).is_some_and(|s| s.expr().is_some()) {
            doc.unpreview(self.id, content());
            if let Err(e) = doc.preview_target(self.id, content(), Value::Str(self.draft.clone())) {
                doc.cancel_gesture();
                return End::Failed(e);
            }
        }
        match doc.commit_gesture("edit text", Actor::Human, ts) {
            Some(Err(e)) => End::Failed(format!("{e:?}")),
            _ => {
                if let Some(version) = self.created {
                    doc.merge_with_previous(version, "add text");
                }
                End::Kept
            }
        }
    }
}
