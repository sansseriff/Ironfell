//! Machine states whose values come from patches (`EN-15`, patches.md §3
//! and §4 scenario 2): a cyclic three-state machine where `{a, b}` share a
//! colour and `{b, c}` a position, each leg moving only what differs, and
//! the bubbling operations.

use iron_document::machine::{self, Pinned};
use iron_document::variation::Region;
use iron_document::*;

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

struct Tri {
    store: Store,
    def: NodeId,
    m: NodeId,
    entity: NodeId,
}

const RED: Value = Value::Color([1.0, 0.0, 0.0, 1.0]);
const BLACK: Value = Value::Color([0.0, 0.0, 0.0, 1.0]);

/// `tri`: channels colour (black), x (0) and w (10); states a, b, c;
/// `{a, b}` red, `{b, c}` at x 100 and w 20; one linear second between any
/// two. One instance, in a.
fn tri() -> Tri {
    let mut store = Store::new();
    let plan = edit::plan(
        &store,
        r##"<edit>
          <library id="$lib">
            <definition id="$d" name="tri">
              <port_spec name="vis" kind="value" dir="in" signal="a" datatype="choice(a|b|c)"/>
              <channel id="$col" name="colour" value="#000000"/>
              <channel id="$x" name="x" value="0"/>
              <channel id="$w" name="w" value="10"/>
              <machine id="$m" name="vis">
                <state name="a"/>
                <state name="b"/>
                <state name="c"/>
                <patch name="warm" states="a b" args.colour="#ff0000"/>
                <patch name="far" states="b c" args.x="100" args.w="20"/>
                <transition from="*" to="*" ms="1000" ease="linear"/>
              </machine>
              <template notation="free"><rect name="r" w="{= $w}" h="10" x="{= $x}" fill.color="{= $col}"/></template>
            </definition>
          </library>
          <composition id="$c" name="c" dims="2d"/>
          <place def="$d" in="$c" id="$e"/>
        </edit>"##,
        None,
    )
    .unwrap_or_else(|f| panic!("{}", f.message()));
    let summary = plan.summary.join("\n");
    store.apply(tx("tri", plan.ops)).unwrap_or_else(|e| panic!("{e:?}"));
    let doc = store.tree();
    let def = doc.nodes_of_type(registry::TypeId::lookup("definition").unwrap()).find(|&d| machine::machines(doc, d).len() == 1).unwrap();
    let m = machine::machines(doc, def)[0].0;
    let line = summary.lines().find(|l| l.contains("<placed")).unwrap();
    let start = line.find("entity=\"").unwrap() + 8;
    let entity = line[start..start + line[start..].find('"').unwrap()].parse().unwrap();
    let mut t = Tri { store, def, m, entity };
    t.store.advance_machines(0.0);
    t
}

impl Tri {
    fn pose(&self, state: &str) -> Vec<Value> {
        let read = |l: Leaf| self.store.resolved(l.node, l.path);
        let p = machine::pose(self.store.tree(), &read, self.def, self.m, state).unwrap();
        machine::channels(self.store.tree(), self.def).into_iter().map(|(c, ..)| p[&c].clone()).collect()
    }

    /// What the instance shows: (colour, x, w).
    fn shown(&self) -> Vec<Value> {
        machine::channels(self.store.tree(), self.def).into_iter().map(|(c, ..)| self.store.resolved(NodeId::expanded(self.entity, c).unwrap(), "channel.value".parse().unwrap()).unwrap()).collect()
    }

    fn go(&mut self, state: &str) {
        let op = Op::Set { id: self.entity, path: "args.vis".parse().unwrap(), slot: Slot::Const(Value::Enum(state.into())) };
        self.store.apply(tx("go", vec![op])).unwrap();
    }

    fn state(&self, name: &str) -> NodeId {
        let doc = self.store.tree();
        doc.children(self.m).iter().copied().find(|&s| doc.live(s).unwrap().ty.name() == "state" && doc.get::<facet::Name>(s).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap()
    }

    /// The patch giving `channel` its value at `at`, and its states.
    fn patch(&self, channel: &str, at: &str) -> Option<(NodeId, String)> {
        machine::setter(self.store.tree(), self.m, at, channel).map(|p| (p.id, p.region.print()))
    }

    fn run(&mut self, label: &str, ops: Result<Vec<Op>, String>) {
        self.store.apply(tx(label, ops.unwrap())).unwrap_or_else(|e| panic!("{e:?}"));
    }
}

fn n(x: f64) -> Value {
    Value::Number(x)
}

#[test]
fn shared_values_give_each_leg_only_what_differs() {
    let mut t = tri();
    assert_eq!(t.pose("a"), vec![RED, n(0.0), n(10.0)]);
    assert_eq!(t.pose("b"), vec![RED, n(100.0), n(20.0)]);
    assert_eq!(t.pose("c"), vec![BLACK, n(100.0), n(20.0)]);
    // Each arrow moves what differs, and names the patches it crosses.
    let read = |l: Leaf| t.store.resolved(l.node, l.path);
    let doc = t.store.tree();
    let moves = |x: &str, y: &str| machine::arrow(doc, &read, t.def, t.m, x, y).unwrap().2;
    assert_eq!(moves("a", "b"), vec!["x", "w"]);
    assert_eq!(moves("b", "c"), vec!["colour"]);
    assert_eq!(moves("c", "a"), vec!["colour", "x", "w"]);
    let (entering, leaving, _) = machine::arrow(doc, &read, t.def, t.m, "a", "c").unwrap();
    assert_eq!((entering.len(), leaving.len()), (1, 1), "far starts, warm stops");
    // Round the cycle: a → b keeps the colour still and slides x.
    assert_eq!(t.shown(), vec![RED, n(0.0), n(10.0)]);
    t.go("b");
    t.store.advance_machines(1.0);
    t.store.advance_machines(1.5);
    assert_eq!(t.shown(), vec![RED, n(50.0), n(15.0)], "half way a → b");
    t.store.advance_machines(2.5);
    t.go("c");
    t.store.advance_machines(3.0);
    t.store.advance_machines(3.5);
    assert_eq!(t.shown(), vec![Value::Color([0.5, 0.0, 0.0, 1.0]), n(100.0), n(20.0)], "half way b → c: only the colour");
    t.store.advance_machines(4.5);
    t.go("a");
    t.store.advance_machines(5.0);
    t.store.advance_machines(5.5);
    assert_eq!(t.shown(), vec![Value::Color([0.5, 0.0, 0.0, 1.0]), n(50.0), n(15.0)], "half way c → a: everything");
    t.store.advance_machines(6.5);
    assert_eq!(t.shown(), vec![RED, n(0.0), n(10.0)], "back where it started");
}

#[test]
fn an_edit_changes_what_shares_it_until_it_is_made_this_states_own() {
    let mut t = tri();
    let col = machine::channels(t.store.tree(), t.def)[0].0;
    let blue = Value::Color([0.0, 0.0, 1.0, 1.0]);
    // Pinned to b, the colour comes from {a, b}: an edit there changes a too.
    t.store.pin_state(Some(Pinned::state(t.def, t.m, "b")));
    t.store.apply(tx("blue", vec![Op::Set { id: col, path: "channel.value".parse().unwrap(), slot: Slot::Const(blue.clone()) }])).unwrap();
    assert_eq!(t.pose("a")[0], blue, "a shares it");
    assert_eq!(t.pose("b")[0], blue);
    assert_eq!(t.pose("c")[0], BLACK);
    // This state only: b gets its own colour, so the next edit leaves a be.
    let (warm, region) = t.patch("colour", "b").unwrap();
    assert_eq!(region, "a b");
    let b = t.state("b");
    let read = |l: Leaf| t.store.resolved(l.node, l.path);
    let ops = machine::own_value_ops(t.store.tree(), &read, b, "colour");
    t.run("own", ops);
    assert_eq!(t.patch("colour", "b").unwrap().1, "b");
    t.store.apply(tx("red", vec![Op::Set { id: col, path: "channel.value".parse().unwrap(), slot: Slot::Const(RED) }])).unwrap();
    assert_eq!((t.pose("a")[0].clone(), t.pose("b")[0].clone()), (blue.clone(), RED));
    // Reset at b: b's own value goes, and {a, b}'s shows again.
    t.run("reset", machine::reset_value_ops(t.store.tree(), b, "colour"));
    assert_eq!(t.pose("b")[0], blue);
    assert_eq!(t.patch("colour", "b").unwrap().0, warm, "b's own patch, empty, went");
    assert!(machine::reset_value_ops(t.store.tree(), t.state("a"), "w").is_err(), "nothing sets w in a");
}

#[test]
fn patches_widen_narrow_and_split() {
    let mut t = tri();
    let (far, _) = t.patch("x", "b").unwrap();
    // Bubble up: far applies in a too, so every state is at 100.
    t.run("widen", machine::widen_ops(t.store.tree(), far, "a", true));
    assert_eq!(t.pose("a"), vec![RED, n(100.0), n(20.0)]);
    // Push down: c no longer.
    t.run("narrow", machine::widen_ops(t.store.tree(), far, "c", false));
    assert_eq!(t.pose("c"), vec![BLACK, n(0.0), n(10.0)]);
    assert_eq!(t.patch("x", "a").unwrap().1, "a b");
    // Split: the width alone goes to {b, c}; the position stays in {a, b}.
    t.run("split", machine::split_ops(t.store.tree(), far, &["w".into()], &Region::parse("b c")));
    assert_eq!(t.pose("a"), vec![RED, n(100.0), n(10.0)]);
    assert_eq!(t.pose("b"), vec![RED, n(100.0), n(20.0)]);
    assert_eq!(t.pose("c"), vec![BLACK, n(0.0), n(20.0)]);
    let (wide, _) = t.patch("w", "c").unwrap();
    assert_ne!(wide, far, "a patch of its own");
    // Splitting every value of a patch just moves it.
    t.run("move", machine::split_ops(t.store.tree(), wide, &["w".into()], &Region::parse("c")));
    assert_eq!(t.patch("w", "c").unwrap(), (wide, "c".into()));
    // A narrower patch inside a wider one wins where both apply.
    assert!(machine::split_ops(t.store.tree(), wide, &["x".into()], &Region::parse("c")).is_err(), "it does not set x");
}

#[test]
fn renaming_and_deleting_a_state_update_the_patches() {
    let mut t = tri();
    let b = t.state("b");
    t.run("rename", machine::rename_state_ops(t.store.tree(), b, "mid"));
    assert_eq!(t.patch("colour", "mid").unwrap().1, "a mid");
    assert_eq!(t.pose("mid"), vec![RED, n(100.0), n(20.0)]);
    let a = t.state("a");
    t.run("delete", machine::delete_state_ops(t.store.tree(), a));
    assert_eq!(t.patch("colour", "mid").unwrap().1, "mid");
    // Deleting mid leaves warm naming nothing: it goes.
    let mid = t.state("mid");
    t.run("delete", machine::delete_state_ops(t.store.tree(), mid));
    assert_eq!(machine::patches(t.store.tree(), t.m).len(), 1, "only far is left");
    assert_eq!(t.patch("x", "c").unwrap().1, "c");
}
