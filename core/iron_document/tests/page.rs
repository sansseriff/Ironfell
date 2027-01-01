//! The page a test's shapes go in. The store refuses a shape at the root of
//! the document (`TypeSpec::may_be_root`, EN-18): anything drawn needs the 2D
//! space of a page, so a test that draws makes one first.

use iron_document::facet::{Composition, Name};
use iron_document::*;

/// The op that makes a 2D composition named "page" at the root, as `id`.
pub fn page_op(id: NodeId, order: OrderKey) -> Op {
    let mut name = Name::default();
    name.text = Slot::Const(Value::Str("page".into()));
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    Op::Create { id, ty: TypeId::lookup("composition").unwrap(), parent: None, order, facets: vec![name.wrap(), c.wrap()] }
}

/// Makes a page in its own transaction and returns it.
pub fn page(store: &mut Store) -> NodeId {
    let id = store.authored().next_id();
    let tx = TransactionInput { label: "page".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![page_op(id, OrderKey::first())], exact: false };
    store.apply(tx).unwrap();
    id
}

/// Shows `page` in a view, as the app's viewport does: with the gate deciding
/// (`set_observe_all(false)`), what is on no shown page rests.
pub fn show(store: &mut Store, page: NodeId) -> ObserverId {
    store.observe(Interest::Region { composition: page, rect: [-10_000.0, -10_000.0, 20_000.0, 20_000.0], zoom: 1.0 })
}

/// The document's first page, made in its own transaction if it has none.
pub fn page_of(store: &mut Store) -> NodeId {
    let doc = store.tree();
    match doc.roots().iter().copied().find(|&r| doc.live(r).is_some_and(|n| n.ty.name() == "composition")) {
        Some(page) => page,
        None => page(store),
    }
}

/// A reader who counts: `n` is a step that takes its time, the first being 0; −1: before the first.
pub trait Count {
    fn step(&self, text: NodeId, n: i64) -> Result<Option<NodeId>, String>;
    fn go_to(&mut self, text: NodeId, n: i64, how: reading::How) -> Result<(Option<line::Step>, f64), String>;
}
impl Count for Store {
    fn step(&self, text: NodeId, n: i64) -> Result<Option<NodeId>, String> {
        let Ok(n) = usize::try_from(n) else { return Ok(None) };
        line::story(self.tree(), text).steps.iter().filter(|s| !s.cut).nth(n).map(|s| Some(s.id)).ok_or_else(|| format!("no step {n}"))
    }
    fn go_to(&mut self, text: NodeId, n: i64, how: reading::How) -> Result<(Option<line::Step>, f64), String> {
        let step = self.step(text, n)?;
        self.read_to(text, step, how)
    }
}
