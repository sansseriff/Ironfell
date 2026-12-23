//! The document a new scope starts from (scopes.md §6): a 2D page named
//! `main`, a library and a model.

use crate::facet::{Composition, Name};
use crate::*;

pub fn starter() -> String {
    let mut store = Store::new();
    let ids = store.authored().next_ids(3);
    let mut order = OrderKey::first();
    let mut ops = Vec::new();
    for (id, (ty, name)) in ids.into_iter().zip([("composition", "main"), ("library", "library"), ("model", "model")]) {
        let mut named = Name::default();
        named.text = Slot::Const(Value::Str(name.into()));
        let mut facets = vec![named.wrap()];
        if ty == "composition" {
            facets.push(Composition::default().wrap());
        }
        ops.push(Op::Create { id, ty: TypeId::lookup(ty).expect("registered type"), parent: None, order: order.clone(), facets });
        order = OrderKey::after(&order);
    }
    store
        .apply(TransactionInput { label: "new scope".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false })
        .expect("the starter document applies");
    store.clear_history();
    store.save()
}
