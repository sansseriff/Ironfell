//! What a person does while a text is read (plans/specs/steps-in-the-document.md §4–6): what they change where the text has set it is tried and not
//! saved, one action has one outcome, undo goes by what they did last, and the time of a page is worked out and never written.
//! The last test compares it all with a second reader, written from the page and not from the code.

use crate::page::Count;
use iron_document::reading::How;
use iron_document::*;
use std::collections::BTreeMap;

fn edit(store: &mut Store, xml: &str) {
    let (tx, _) = iron_document::edit::transaction(store, xml, "t", Actor::Model).unwrap_or_else(|e| panic!("{e}\n{xml}"));
    store.apply(tx).unwrap();
}
fn named(store: &Store, name: &str) -> NodeId {
    let doc = store.tree();
    let mut todo: Vec<NodeId> = doc.roots().to_vec();
    while let Some(n) = todo.pop() {
        if doc.get::<facet::Name>(n).and_then(|n| n.text.constant()).and_then(Value::as_str) == Some(name) { return n }
        todo.extend(doc.children(n).iter().copied());
    }
    panic!("no {name}")
}
fn read(store: &Store, name: &str, leaf: &str) -> Value { store.resolved(named(store, name), leaf.parse().unwrap()).unwrap() }
fn num(store: &Store, name: &str, leaf: &str) -> f64 { read(store, name, leaf).as_f64().unwrap() }
/// What is saved, but for how many transactions it took.
fn kept(s: &Store) -> String { s.save().split_once("\n").unwrap().1.to_owned() }
fn hand(store: &mut Store, to: &[(&str, &str, f64)]) {
    for (name, leaf, v) in to {
        let id = named(store, name);
        store.preview(id, leaf.parse().unwrap(), Value::Number(*v));
    }
    let _ = store.commit_gesture("drag", Actor::Human, 0);
}

/// A shows B, B shows C; C is by itself too. On each a rect a clip takes from 0 to 100 in 4 s.
fn pages(text: &str) -> (Store, NodeId) {
    let mut store = Store::new();
    let page = |n: &str, inner: &str| format!(r##"<composition id="${n}" name="{n}" dims="2d"><let name="pitch{n}" value="2"/><rect id="$r{n}" name="r{n}" x="0" y="0" w="10" h="10"/>{inner}</composition>
        <clip in="${n}" id="$k{n}" name="fall{n}" start="0" prop="transform2d.y"><key t="0" value="0" easing="linear"/><key t="4" value="100"/></clip><link from="$k{n}" to="$r{n}" rel="animates"/>"##);
    edit(&mut store, &format!("<edit>{}{}{}<narrative id=\"$n\" name=\"a story\"/><write narrative=\"$n\">{text}</write></edit>", page("C", ""), page("B", r#"<embed source="$C"/>"#), page("A", r#"<embed source="$B"/>"#)));
    let n = named(&store, "a story");
    (store, n)
}
fn times(s: &Store) -> [f64; 3] { ["A", "B", "C"].map(|p| s.playhead(named(s, p))) }
fn falls(s: &Store) -> [f64; 3] { ["rA", "rB", "rC"].map(|r| num(s, r, "transform2d.y") / 25.) }
fn clocks(s: &Store) -> [Option<f64>; 3] { ["A", "B", "C"].map(|p| s.clock_of(named(s, p)).and_then(|c| s.resolved(c, "clock.t".parse().unwrap())).and_then(|v| v.as_f64())) }

#[test]
fn the_time_of_a_page_is_worked_out_and_its_own_stands_beneath() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[One.]{pitchA=3}\n\n:go[Two.]{time=2}\n\n:go[Three.]{time=3}");
    let (a, b, c) = (named(&s, "A"), named(&s, "B"), named(&s, "C"));
    s.set_playhead(a, 0.5);
    s.set_playhead(b, 1.);
    s.set_playhead(c, 1.5);
    let own = |s: &Store| { let t = times(s); assert_eq!((falls(s), clocks(s)), (t, t.map(Some))); t };
    let mine = own(&s);
    assert_eq!(mine, [0.5, 1., 1.5]);
    s.go_to(n, 1, How::At(1.)).unwrap();
    assert_eq!(own(&s), [2., 2., 2.], "what a page shows goes with it");
    // Someone puts one that is shown in it elsewhere, and what that shows goes with that.
    s.set_playhead(b, 1.);
    assert_eq!(own(&s), [2., 1., 1.]);
    s.go_to(n, 2, How::At(0.5)).unwrap();
    assert_eq!(own(&s), [2.5, 1., 1.], "no later step says anything of it");
    s.set_playhead(a, 0.25);
    assert_eq!(own(&s), [0.25, 1., 1.]);
    s.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(own(&s), [0., 0., 0.], "back, before it was tried");
    s.stop_reading();
    assert_eq!(own(&s), mine, "as if no one had read");
}

#[test]
fn a_clock_that_is_made_while_a_text_says_the_time_has_the_page_s_own() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    let a = named(&s, "A");
    let k = s.ensure_clock(a).unwrap();
    assert_eq!((times(&s)[0], s.resolved(k, "clock.t".parse().unwrap())), (2., Some(Value::Number(2.))));
    s.stop_reading();
    assert_eq!((times(&s)[0], falls(&s)[0], clocks(&s)[0]), (0., 0., Some(0.)));
}

#[test]
fn a_ruler_that_is_dragged_shows_where_it_is_and_lets_go_with_esc() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}\n\n:go[Three.]{time=3}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    let a = named(&s, "A");
    let k = s.ensure_clock(a).unwrap();
    let t: facet::LeafPath = "clock.t".parse().unwrap();
    s.begin_gesture(&[k]);
    s.preview(k, t, Value::Number(1.));
    assert_eq!((times(&s), falls(&s)), ([1.; 3], [1.; 3]));
    s.cancel_gesture();
    assert_eq!((times(&s), falls(&s), clocks(&s)[0]), ([2.; 3], [2.; 3], Some(2.)));
    s.begin_gesture(&[k]);
    s.preview(k, t, Value::Number(1.));
    assert!(s.commit_gesture("ruler", Actor::Human, 0).is_none());
    assert_eq!((times(&s), falls(&s)), ([1.; 3], [1.; 3]));
    assert!(s.untry());
    assert_eq!((times(&s), falls(&s)), ([2.; 3], [2.; 3]));
}

#[test]
fn play_goes_from_what_is_shown_and_leaves_the_page_s_own_clock_alone() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}");
    let a = named(&s, "A");
    let was = s.save();
    s.set_playhead(a, 0.5);
    s.play(a, true, None).unwrap();
    s.advance(1.);
    s.go_to(n, 0, How::At(1.)).unwrap();
    s.advance(2.);
    assert_eq!(times(&s), [2.; 3], "it does not run by itself while the text says its time");
    s.play(a, true, None).unwrap();
    s.advance(3.);
    s.advance(3.5);
    let t = times(&s);
    assert!(t[0] > 2.4 && falls(&s) == t, "{t:?}");
    assert!(!s.untry(), "to play is no change to take back");
    s.play(a, false, None).unwrap();
    s.advance(4.);
    assert_eq!(times(&s), t);
    // A hand puts it elsewhere while it plays: it goes on from there, and stops at the end.
    let on = |s: &Store| s.resolved(s.clock_of(a).unwrap(), "clock.playing".parse().unwrap());
    s.play(a, true, None).unwrap();
    s.set_playhead(a, 3.);
    s.advance(4.5);
    assert_eq!((times(&s), on(&s)), ([3.5; 3], Some(Value::Bool(true))));
    s.advance(9.);
    assert_eq!((times(&s), on(&s)), ([4.; 3], Some(Value::Bool(false))));
    // From the beginning, while it plays.
    s.play(a, true, None).unwrap();
    s.play(a, true, Some(1.)).unwrap();
    assert_eq!(times(&s), [1.; 3]);
    s.play(a, false, None).unwrap();
    // From the beginning again: that is one act with the play, and no other.
    s.play(a, true, Some(0.)).unwrap();
    assert_eq!((times(&s), s.can_untry()), ([0.; 3], true), "but the hand's");
    s.play(a, false, None).unwrap();
    s.stop_reading();
    assert_eq!((times(&s)[0], s.save()), (0.5, was));
    s.advance(10.);
    assert_eq!(times(&s)[0], 1.5, "and goes on as it did");
}

#[test]
fn an_edit_that_moves_the_time_of_a_page_that_is_read_is_one_transaction() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}\n\n:go[Three.]{pitchA=9}");
    s.go_to(n, 1, How::At(1.)).unwrap();
    let (block, two) = (narrative::blocks(s.tree(), n)[1].0, s.step(n, 0).unwrap().unwrap());
    edit(&mut s, &format!(r#"<edit><rewrite block="{block}">:go[Two.]{{{two} time=4}}</rewrite></edit>"#));
    assert_eq!((times(&s), falls(&s), num(&s, "pitchA", "let.value")), ([4.; 3], [4.; 3], 9.));
    s.undo(0).unwrap().unwrap();
    assert_eq!((times(&s), falls(&s)), ([2.; 3], [2.; 3]));
    s.redo(0).unwrap().unwrap();
    assert_eq!((times(&s), falls(&s)), ([4.; 3], [4.; 3]));
}

#[test]
fn one_action_is_tried_whole_or_saved_whole() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.x=40}\n\n:go[Two.]{pitchC=9}\n\n:go[Three.]{rC.x=60}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    let was = kept(&s);
    let at = |s: &Store| (num(s, "rC", "transform2d.x"), num(s, "rC", "size.w"), num(s, "pitchC", "let.value"));
    hand(&mut s, &[("rC", "transform2d.x", 7.), ("rC", "size.w", 8.)]);
    assert_eq!((at(&s), kept(&s)), ((7., 8., 2.), was.clone()), "the text had set one of them");
    // Another action on what is tried is tried.
    hand(&mut s, &[("rC", "size.w", 9.)]);
    assert_eq!((at(&s), kept(&s)), ((7., 9., 2.), was.clone()));
    // What the text has not set is saved, and is then what undo takes back first.
    s.set_through_handle(named(&s, "pitchC"), "let.value".parse().unwrap(), Value::Number(5.), "typed", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(at(&s), (7., 9., 5.));
    assert!(!s.can_untry());
    s.undo(0).unwrap().unwrap();
    assert_eq!((at(&s), kept(&s)), ((7., 9., 2.), was.clone()));
    // Typed, over what the text has set.
    assert!(s.set_through_handle(named(&s, "rC"), "transform2d.x".parse().unwrap(), Value::Number(11.), "typed", Actor::Human, 0).unwrap().is_none());
    assert_eq!((at(&s), kept(&s)), ((11., 9., 2.), was.clone()));
    assert!(s.untry() && !s.untry());
    assert_eq!(at(&s), (7., 9., 2.));
    s.go_to(n, 1, How::At(1.)).unwrap();
    assert_eq!(at(&s), (7., 9., 9.), "a step that says nothing of it leaves it");
    s.go_to(n, 2, How::At(0.5)).unwrap();
    assert_eq!(at(&s), (33.5, 9., 9.), "a later one takes it from there");
    s.go_to(n, 2, How::At(1.)).unwrap();
    assert_eq!(at(&s), (60., 9., 9.), "and ends what was tried of it, but not another");
    s.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(at(&s), (40., 9., 2.), "back at the place of the second");
    s.go_to(n, 0, How::At(0.5)).unwrap();
    assert_eq!(at(&s), (20., 10., 2.), "and before it");
    s.go_to(n, 0, How::At(1.)).unwrap();
    // An agent says what it writes to: beneath the text.
    let r = named(&s, "rC");
    edit(&mut s, &format!(r#"<edit><set id="{r}" x="3" w="4"/></edit>"#));
    assert_eq!(at(&s), (40., 4., 2.));
}

#[test]
fn a_change_lies_over_what_a_clip_gives_and_a_try_ends_with_what_it_lies_over() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.y=0}\n\n:go[Two.]{pitchC=9}");
    let c = named(&s, "C");
    s.set_playhead(c, 2.);
    s.go_to(n, 0, How::At(0.5)).unwrap();
    assert_eq!(num(&s, "rC", "transform2d.y"), 25., "half way from where the clip has it");
    s.play(c, true, None).unwrap();
    s.advance(1.);
    s.advance(2.);
    assert_eq!((times(&s)[2], num(&s, "rC", "transform2d.y")), (3., 37.5), "which goes on beneath");
    // An engine is on until a step; someone turns it off and on.
    let text = "::view{show=springs}\n\n:go[On.]{running=true until=off}\n\n:go[Look.]{}\n\n:go[Off.]{as=off}\n\n:go[After.]{}";
    let mut s = Store::new();
    edit(&mut s, &format!(r##"<edit><composition id="$c" name="springs" dims="2d"><let name="running" value="false"/></composition><narrative id="$n" name="a story"/><write narrative="$n">{text}</write></edit>"##));
    let n = named(&s, "a story");
    let (run, v): (_, facet::LeafPath) = (named(&s, "running"), "let.value".parse().unwrap());
    s.go_to(n, 0, How::At(1.)).unwrap();
    for on in [false, true] {
        s.set_through_handle(run, v, Value::Bool(on), "switch", Actor::Human, 0).unwrap();
        assert_eq!(read(&s, "running", "let.value"), Value::Bool(on));
    }
    s.go_to(n, 1, How::At(1.)).unwrap();
    assert_eq!(read(&s, "running", "let.value"), Value::Bool(true));
    s.go_to(n, 2, How::At(1.)).unwrap();
    assert_eq!(read(&s, "running", "let.value"), Value::Bool(false), "it stops where the text has it stop");
    s.set_through_handle(run, v, Value::Bool(true), "switch", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(read(&s, "running", "let.value"), Value::Bool(true), "the text says nothing of it here");
}

#[test]
fn an_action_is_what_it_was_when_it_began() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.x=40}\n\n:go[Two.]{rC.x=50}");
    let (r, x): (_, facet::LeafPath) = (named(&s, "rC"), "transform2d.x".parse().unwrap());
    let was = s.save();
    let mut drag = |s: &mut Store, actor, meanwhile: &dyn Fn(&mut Store)| {
        s.go_to(n, 0, How::At(1.)).unwrap();
        s.begin_gesture(&[r]);
        s.preview(r, x, Value::Number(7.));
        meanwhile(s);
        let _ = s.commit_gesture("drag", actor, 0);
        num(s, "rC", "transform2d.x")
    };
    assert_eq!((drag(&mut s, Actor::Human, &|s| s.stop_reading()), s.save()), (0., was.clone()), "the text was left: nothing comes of it");
    assert_eq!((drag(&mut s, Actor::Human, &|s| { s.go_to(n, 1, How::At(1.)).unwrap(); }), s.save()), (50., was.clone()), "a later step has it");
    assert_eq!((drag(&mut s, Actor::Human, &|_| ()), s.save()), (7., was.clone()));
    assert_eq!((drag(&mut s, Actor::Human, &|s| { s.stop_reading(); s.go_to(n, 0, How::At(1.)).unwrap(); }), s.save()), (40., was.clone()), "nor if it is read again: that is another time");
    // The same key again is no new act.
    let again = TransactionInput { label: "a".into(), actor: Actor::Human, ts: 0, idempotency_key: Some("k".into()), ops: vec![Op::Set { id: named(&s, "pitchA"), path: "let.value".parse().unwrap(), slot: Slot::Const(Value::Number(5.)) }], exact: false };
    s.apply(again.clone()).unwrap();
    assert_eq!(drag(&mut s, Actor::Human, &|_| ()), 7.);
    s.apply(again).unwrap();
    assert!(s.untry());
    // An agent says what it writes to.
    s.stop_reading();
    assert_eq!(drag(&mut s, Actor::Model, &|_| ()), 40.);
    s.stop_reading();
    assert_eq!(num(&s, "rC", "transform2d.x"), 7.);
}

#[test]
fn to_take_a_formula_away_is_saved() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.x=40}");
    let (r, x): (_, facet::LeafPath) = (named(&s, "rC"), "transform2d.x".parse().unwrap());
    let p = named(&s, "pitchC");
    edit(&mut s, &format!(r#"<edit><set id="{r}" x="{{= {p}.let.value * 3}}"/></edit>"#));
    s.go_to(n, 0, How::At(1.)).unwrap();
    let write = |s: &mut Store, v: f64| s.apply(TransactionInput { label: "x".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: r, path: x, slot: Slot::Const(Value::Number(v)) }], exact: false }).unwrap().replayed;
    assert_eq!((write(&mut s, 5.), num(&s, "rC", "transform2d.x"), s.can_untry()), (false, 40., false));
    assert_eq!((write(&mut s, 7.), num(&s, "rC", "transform2d.x"), s.can_untry()), (true, 7., true));
    s.stop_reading();
    assert_eq!(num(&s, "rC", "transform2d.x"), 5.);
}

#[test]
fn a_try_ends_with_the_change_it_lies_over() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.x=40}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    hand(&mut s, &[("rC", "transform2d.x", 7.), ("rC", "size.w", 8.)]);
    hand(&mut s, &[("rC", "size.w", 9.)]);
    let (block, one) = (narrative::blocks(s.tree(), n)[1].0, s.step(n, 0).unwrap().unwrap());
    edit(&mut s, &format!(r#"<edit><rewrite block="{block}">:go[One.]{{{one} pitchC=5}}</rewrite></edit>"#));
    assert_eq!((num(&s, "rC", "transform2d.x"), num(&s, "rC", "size.w")), (0., 10.), "the text says nothing of it any more, nor of what lay over it");
}

#[test]
fn what_lies_over_a_clip_goes_with_it_whoever_moves_the_page() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.y=0}");
    let c = named(&s, "C");
    s.set_playhead(c, 2.);
    s.go_to(n, 0, How::At(0.5)).unwrap();
    let seen = |s: &Store| (falls(s)[2], times(s)[2]);
    s.set_playhead(c, 3.);
    assert_eq!(seen(&s), (1.5, 3.));
    let k = s.ensure_clock(c).unwrap();
    s.begin_gesture(&[k]);
    s.preview(k, "clock.t".parse().unwrap(), Value::Number(1.));
    assert_eq!(seen(&s), (0.5, 1.));
    s.cancel_gesture();
    assert_eq!(seen(&s), (1.5, 3.));
}

#[test]
fn a_ruler_says_the_same_while_it_is_dragged_as_after() {
    let ruler = |s: &mut Store, page: &str, t: f64| {
        let k = s.ensure_clock(named(s, page)).unwrap();
        s.begin_gesture(&[k]);
        s.preview(k, "clock.t".parse().unwrap(), Value::Number(t));
        let during = (times(s), falls(s), clocks(s)[1..].to_vec());
        let _ = s.commit_gesture("ruler", Actor::Human, 0);
        assert_eq!((times(s), falls(s), clocks(s)[1..].to_vec()), during);
        during.0
    };
    // One that is shown in the page the text drives.
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(ruler(&mut s, "B", 1.), [2., 1., 1.]);
    // And one that shows it: its own is moved, and those the text drives stay, and are as they were after.
    let (mut s, n) = pages("::view{show=B}\n\n:go[Two.]{time=2}");
    for p in ["A", "B", "C"] { let p = named(&s, p); s.set_playhead(p, 0.5); }
    s.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(ruler(&mut s, "A", 1.), [1., 2., 2.]);
    s.stop_reading();
    assert_eq!((times(&s), falls(&s), clocks(&s)), ([1., 0.5, 0.5], [1., 0.5, 0.5], [Some(1.), Some(0.5), Some(0.5)]));
}

/// Every way to change a value, where the text has set it, where it was tried, and where neither: what is seen after it is what was entered, and it is
/// saved only in the last.
#[test]
fn what_was_entered_is_what_is_seen() {
    let ways: [(&str, fn(&mut Store, NodeId)); 8] = [
        ("dragged", |s, k| { s.preview(k, "let.value".parse().unwrap(), Value::Number(5.)); let _ = s.commit_gesture("a", Actor::Human, 0); }),
        ("typed", |s, k| { s.set_through_handle(k, "let.value".parse().unwrap(), Value::Number(5.), "a", Actor::Human, 0).unwrap(); }),
        ("written", |s, k| { s.apply(TransactionInput { label: "a".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: k, path: "let.value".parse().unwrap(), slot: Slot::Const(Value::Number(5.)) }], exact: false }).unwrap(); }),
        ("pressed", |s, _| { let b = named(s, "b"); s.fire(b, "click", Actor::Human, 0).unwrap(); }),
        ("held", |s, _| { let b = named(s, "b"); s.pointer_action(b, "drag", [5., 0., 0., 0., 0.]).unwrap(); let _ = s.commit_gesture("a", Actor::Human, 0); }),
        ("held, for the session", |s, _| { let b = named(s, "c"); s.pointer_action(b, "drag", [5., 0., 0., 0., 0.]).unwrap(); assert_eq!(num(s, "s", "let.value"), 5.); let _ = s.commit_gesture("a", Actor::Human, 0); }),
        ("pressed, for the session", |s, _| { let b = named(s, "c"); s.fire(b, "click", Actor::Human, 0).unwrap(); }),
        ("pressed, both", |s, _| { let b = named(s, "d"); s.fire(b, "click", Actor::Human, 0).unwrap(); }),
    ];
    for (way, act) in ways {
        for place in 0..3 {
            let mut s = Store::new();
            edit(&mut s, r##"<edit><composition id="$c" name="p" dims="2d"><let id="$k" name="k" value="1"/><let id="$s" name="s" keep="session" value="1"/><let name="other" value="1"/>
                <group><rect name="b" w="9" h="9"/><on event="click" target="$k" to="5"/><on id="$d" event="drag" target="$k" to="{= $d.on.dx}"/></group><group><rect name="c" w="9" h="9"/><on event="click" target="$s" to="5"/><on id="$e" event="drag" target="$s" to="{= $e.on.dx}"/></group>
                <group><rect name="d" w="9" h="9"/><on event="click" target="$k" to="5"/><on event="click" target="$s" to="5"/></group></composition>
                <narrative id="$n" name="a story"/><write narrative="$n">::view{show=p}\n\n:go[One.]{other=2}\n\n:go[Two.]{k=9 s=9}</write></edit>"##.replace("\\n", "\n").as_str());
            let (n, k, session) = (named(&s, "a story"), named(&s, "k"), way.contains("session"));
            let was = s.save();
            if place == 1 && session {
                // Pressed before: the text goes over that too.
                act(&mut s, k);
                assert_eq!(num(&s, "s", "let.value"), 5.);
                s.go_to(n, 1, How::At(1.)).unwrap();
                assert_eq!(num(&s, "s", "let.value"), 9.);
                s.stop_reading();
                assert_eq!(num(&s, "s", "let.value"), 5.);
                s.set_state(Leaf { node: named(&s, "s"), path: "let.value".parse().unwrap() }, Value::Number(1.)).unwrap();
            }
            s.go_to(n, i64::from(place > 0), How::At(1.)).unwrap();
            if place == 2 { for l in ["k", "s"] { let l = named(&s, l); assert!(s.try_values(vec![(Leaf { node: l, path: "let.value".parse().unwrap() }, Value::Number(7.))])); } }
            act(&mut s, k);
            let seen = (num(&s, "k", "let.value"), num(&s, "s", "let.value"));
            let beside = [1., 9., 7.][place];
            assert_eq!(seen, if session { (beside, 5.) } else if way.contains("both") { (5., 5.) } else { (5., beside) }, "{way}, {place}");
            assert_eq!(s.save() == was, place > 0 || session, "{way}, {place}: saved");
            if place > 0 {
                assert!(s.untry(), "{way}");
                assert_eq!((num(&s, "k", "let.value"), num(&s, "s", "let.value")), (beside, beside), "{way}, {place}: taken back whole");
                s.stop_reading();
                assert_eq!((num(&s, "k", "let.value"), num(&s, "s", "let.value")), (1., 1.), "{way}, {place}");
            }
        }
    }
}

/// What is decided when an action begins stands, whatever comes between.
#[test]
fn an_action_goes_where_it_was_going_when_it_began() {
    let begun = || {
        let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{rA.x=7 time=2}");
        let a = named(&s, "A");
        s.set_playhead(a, 0.5);
        s.go_to(n, 0, How::At(1.)).unwrap();
        (s, n)
    };
    let at = |s: &Store| (num(s, "rA", "transform2d.x"), num(s, "rA", "size.w"));
    let (x, w, t): (facet::LeafPath, facet::LeafPath, facet::LeafPath) = ("transform2d.x".parse().unwrap(), "size.w".parse().unwrap(), "clock.t".parse().unwrap());
    // On what was tried only, and left.
    let (mut s, _) = begun();
    let r = named(&s, "rA");
    hand(&mut s, &[("rA", "transform2d.x", 9.), ("rA", "size.w", 32.)]);
    s.begin_gesture(&[r]);
    s.preview(r, w, Value::Number(40.));
    s.stop_reading();
    assert!(s.commit_gesture("a", Actor::Human, 0).is_none());
    assert_eq!(at(&s), (0., 10.));
    // A ruler, and left.
    let (mut s, _) = begun();
    let k = s.ensure_clock(named(&s, "A")).unwrap();
    s.begin_gesture(&[k]);
    s.preview(k, t, Value::Number(1.));
    s.stop_reading();
    assert!(s.commit_gesture("a", Actor::Human, 0).is_none());
    assert_eq!((times(&s)[0], clocks(&s)[0], falls(&s)[0]), (0.5, Some(0.5), 0.5));
    // Begun before anything was read: it is an edit.
    let (mut s, n) = begun();
    s.stop_reading();
    s.begin_gesture(&[r]);
    s.preview(r, x, Value::Number(40.));
    s.go_to(n, 0, How::At(1.)).unwrap();
    assert!(s.commit_gesture("a", Actor::Human, 0).is_some());
    assert_eq!(at(&s).0, 7.);
    s.stop_reading();
    assert_eq!(at(&s).0, 40.);
    // What it lay over goes meanwhile.
    let (mut s, n) = begun();
    s.begin_gesture(&[r]);
    s.preview(r, x, Value::Number(40.));
    let (block, two) = (narrative::blocks(s.tree(), n)[1].0, s.step(n, 0).unwrap().unwrap());
    edit(&mut s, &format!(r#"<edit><rewrite block="{block}">:go[Two.]{{{two} pitchA=5}}</rewrite></edit>"#));
    assert!(s.commit_gesture("a", Actor::Human, 0).is_none());
    assert_eq!((at(&s).0, s.can_untry()), (0., false));
}

#[test]
fn what_is_no_act_of_a_person_or_can_not_be_is_not_tried() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{rA.x=7}");
    let (r, p) = (named(&s, "rA"), named(&s, "pitchA"));
    edit(&mut s, &format!(r#"<edit><set id="{r}" w="{{= {p}.let.value * 3}}"/></edit>"#));
    let set = |id: NodeId, path: &str, v: f64| Op::Set { id, path: path.parse().unwrap(), slot: Slot::Const(Value::Number(v)) };
    let tx = |ops: Vec<Op>, key: Option<&str>| TransactionInput { label: "a".into(), actor: Actor::Human, ts: 0, idempotency_key: key.map(Into::into), ops, exact: false };
    s.apply(tx(vec![set(r, "transform2d.x", 3.)], Some("k"))).unwrap();
    s.go_to(n, 0, How::At(1.)).unwrap();
    hand(&mut s, &[("rA", "transform2d.x", 9.)]);
    // Said again, by a machine.
    assert!(s.apply(tx(vec![set(r, "transform2d.x", 3.)], Some("k"))).unwrap().replayed);
    assert_eq!((num(&s, "rA", "transform2d.x"), s.can_untry()), (9., true));
    // One of them can not be.
    assert!(s.apply(tx(vec![set(r, "transform2d.x", 5.), set(r, "clock.t", 5.)], None)).is_err());
    assert_eq!((num(&s, "rA", "transform2d.x"), s.can_untry()), (9., true));
    // One takes a formula away.
    assert!(!s.apply(tx(vec![set(r, "transform2d.x", 8.), set(r, "size.w", 8.)], None)).unwrap().replayed);
    s.stop_reading();
    assert_eq!((num(&s, "rA", "transform2d.x"), num(&s, "rA", "size.w")), (8., 8.));
}

#[test]
fn what_is_kept_for_the_session_lies_beneath_wherever_the_reader_is() {
    let mut s = Store::new();
    edit(&mut s, "<edit><composition name=\"p\" dims=\"2d\"><let name=\"s\" value=\"1\" keep=\"session\"/></composition><narrative name=\"a story\" id=\"$n\"/><write narrative=\"$n\">::view{show=p}\n\n:go[One.]{s=9}</write></edit>");
    let n = named(&s, "a story");
    s.go_to(n, 0, How::At(0.5)).unwrap();
    s.set_state(Leaf { node: named(&s, "s"), path: "let.value".parse().unwrap() }, Value::Number(5.)).unwrap();
    assert_eq!(num(&s, "s", "let.value"), 7.);
}

#[test]
fn an_agent_s_press_is_saved_also_where_the_text_shows_the_same() {
    let mut s = Store::new();
    edit(&mut s, "<edit><composition name=\"p\" dims=\"2d\"><let id=\"$k\" name=\"k\" value=\"1\"/><group><rect name=\"b\" w=\"9\" h=\"9\"/><on event=\"click\" target=\"$k\" to=\"9\"/></group></composition><narrative name=\"a story\" id=\"$n\"/><write narrative=\"$n\">::view{show=p}\n\n:go[One.]{k=9}</write></edit>");
    let (n, b) = (named(&s, "a story"), named(&s, "b"));
    s.go_to(n, 0, How::At(1.)).unwrap();
    s.fire(b, "click", Actor::Model, 0).unwrap().unwrap();
    s.stop_reading();
    assert_eq!(num(&s, "k", "let.value"), 9.);
}

#[test]
fn undo_goes_by_what_was_done_last() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.x=40 time=2}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    let (p, c): (_, NodeId) = (named(&s, "pitchC"), named(&s, "C"));
    s.set_through_handle(p, "let.value".parse().unwrap(), Value::Number(7.), "typed", Actor::Human, 0).unwrap().unwrap();
    s.undo(0).unwrap().unwrap();
    hand(&mut s, &[("rC", "transform2d.x", 9.)]);
    s.redo(0).unwrap().unwrap();
    assert!(!s.can_untry(), "to do it again was the last");
    s.undo(0).unwrap().unwrap();
    assert_eq!((num(&s, "pitchC", "let.value"), num(&s, "rC", "transform2d.x")), (2., 9.));
    // Put there, and played on from there: back to before both.
    s.set_playhead(c, 1.);
    s.play(c, true, None).unwrap();
    s.advance(1.);
    s.advance(1.5);
    assert_eq!(times(&s)[2], 1.5);
    assert!(s.untry());
    assert_eq!((times(&s)[2], falls(&s)[2]), (2., 2.));
    s.advance(3.);
    assert_eq!(times(&s)[2], 2., "and it plays no more");
}

/// What comes in, what glides and what plays goes on as if nothing were, when something else is edited.
#[test]
fn an_edit_elsewhere_disturbs_nothing_that_is_shown() {
    let seen = |edits: bool| {
        let mut s = Store::new();
        s.set_motion(true);
        edit(&mut s, r##"<edit><composition id="$c" name="p" dims="2d"><let id="$open" name="open" value="false"/><let name="other" value="0"/>
            <group id="$b" name="body" when="{= $open}" when.enter_ms="400"><rect name="panel" w="10" h="10" appearance.opacity="{= $b.when.presence}"/></group>
            <group name="g" x="0" y="0" size.w="400" size.h="100" layout.mode="stack_x" layout.gap="10"><rect name="a" w="{= $open ? 120 : 20}" h="20"/><rect name="b" w="20" h="20"/></group></composition><narrative id="$t" name="a story"/></edit>"##);
        let (n, o, body, b) = (named(&s, "a story"), named(&s, "other"), named(&s, "body"), named(&s, "b"));
        edit(&mut s, &format!("<edit><write narrative=\"{n}\">::view{{show=p}}\n\n:go[One.]{{open=true}}</write></edit>"));
        s.advance(0.);
        s.advance(0.016);
        s.go_to(n, 0, How::At(1.)).unwrap();
        let mut out = Vec::new();
        for t in [0.1, 0.2, 0.3, 0.6, 1., 1.1, 1.2] {
            s.advance(t);
            if edits { s.apply(TransactionInput { label: "x".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: o, path: "let.value".parse().unwrap(), slot: Slot::Const(Value::Number(t)) }], exact: false }).unwrap(); }
            let copies: Vec<NodeId> = s.tree().children(body).iter().flat_map(|k| s.tree().children(*k).iter().copied().chain([*k]).collect::<Vec<_>>()).filter(|k| k.is_expanded()).collect();
            let fade = copies.iter().filter_map(|k| s.resolved(*k, "appearance.opacity".parse().unwrap())?.as_f64()).fold(1., f64::min);
            out.push((fade, s.resolved(b, "transform2d.x".parse().unwrap()).unwrap().as_f64().unwrap()));
        }
        out
    };
    let alone = seen(false);
    assert!(alone[0].0 < 0.5 && alone[0].1 < 130. && alone[6] == (1., 130.), "{alone:?}");
    assert_eq!(seen(true), alone);
}

#[test]
fn a_group_is_taken_apart_as_the_document_has_it() {
    let (mut s, _) = pages("Words.");
    let page = named(&s, "C");
    edit(&mut s, &format!("<edit><group in=\"{page}\" name=\"g\" x=\"5\" y=\"5\"><rect name=\"q\" x=\"1\" y=\"1\" w=\"10\" h=\"10\"/></group></edit>"));
    edit(&mut s, "<edit><narrative id=\"$m\" name=\"other\"/><write narrative=\"$m\">::view{show=C}\n\n:go[One.]{q.x=40}</write></edit>");
    let (n, g) = (named(&s, "other"), named(&s, "g"));
    s.go_to(n, 0, How::At(1.)).unwrap();
    let (ops, _) = commands::ungroup_ops(s.tree(), &|l| s.beneath_text(l).unwrap_or_else(|| s.resolved(l.node, l.path)), &[g]).unwrap();
    s.apply(TransactionInput { label: "ungroup".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
    assert_eq!(num(&s, "q", "transform2d.x"), 40.);
    s.stop_reading();
    assert_eq!(num(&s, "q", "transform2d.x"), 6.);
}

/// A stack moves a child as its sister grows, and a constraint moves another shape with that.
#[test]
fn what_constraints_come_to_while_a_text_is_read_is_not_saved() {
    let mut s = Store::new();
    let plan = iron_document::edit::plan(&s, r#"<edit><composition name="p" dims="2d"><group id="$g" name="g" x="0" y="0" size.w="100" size.h="100" layout.mode="stack_x" layout.gap="10"><rect id="$a" name="a" w="20" h="20"/><rect id="$b" name="b" w="20" h="20"/></group>
        <rect id="$f" name="f" x="30" y="50" w="10" h="10"/><let name="other" value="0"/><constraint id="$c" name="c1" kind="distance" value="50"/></composition></edit>"#, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let rels = s.authored().next_relation_ids(2);
    let mut ops = plan.ops;
    for (id, to, role) in [(rels[0], "$b", "a"), (rels[1], "$f", "b")] {
        let data = [("role".to_owned(), Value::Str(role.into())), ("anchor".to_owned(), Value::Vec2([0., 0.]))].into();
        ops.push(Op::Link { rel: Relation { id, from: plan.aliases["$c"], to: plan.aliases[to], rel: RelKind::Constrains, data } });
    }
    s.apply(TransactionInput { label: "made".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
    edit(&mut s, r#"<edit><narrative id="$n" name="a story"/><write narrative="$n">::view{show=p}

:go[One.]{a.width=60}

:go[Two.]{a.width=110}</write></edit>"#);
    let (n, was) = (named(&s, "a story"), kept(&s));
    let seen = |s: &Store| (num(s, "b", "transform2d.x"), num(s, "f", "transform2d.x"));
    let before = seen(&s);
    s.go_to(n, 0, How::At(1.)).unwrap();
    let (one, saved) = (seen(&s), kept(&s));
    assert!(one.0 == 70. && one.1 != before.1, "it goes along: {one:?}");
    // A hand does something else, or thinks better of it.
    hand(&mut s, &[("other", "let.value", 3.)]);
    assert_eq!(seen(&s), one, "and stays so when a hand is lifted elsewhere");
    s.undo(0).unwrap().unwrap();
    let o = named(&s, "other");
    s.begin_gesture(&[o]);
    s.preview(o, "let.value".parse().unwrap(), Value::Number(4.));
    s.cancel_gesture();
    assert_eq!(seen(&s), one);
    s.go_to(n, 1, How::At(1.)).unwrap();
    hand(&mut s, &[("a", "size.w", 90.)]);
    assert_eq!((saved, kept(&s)), (was.clone(), was));
    s.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(seen(&s), one, "the same place is the same picture");
    // Someone writes something else.
    let other = named(&s, "other");
    edit(&mut s, &format!(r#"<edit><set id="{other}" value="1"/></edit>"#));
    assert_eq!(seen(&s), one);
    let written = s.history().past().last().unwrap();
    assert_eq!((written.ops.len(), written.derived_ops.len()), (1, 0), "{written:?}");
    // Who edits the constraint has it solved, from where the document has things.
    edit(&mut s, "<edit><narrative id=\"$n\" name=\"another\"/><write narrative=\"$n\">::view{show=p}\n\n:go[One.]{f.x=300}</write></edit>");
    s.stop_reading();
    let longer = format!(r#"<edit><set id="{}" value="60"/></edit>"#, named(&s, "c1"));
    edit(&mut s, &longer);
    let should = kept(&s);
    s.undo(0).unwrap().unwrap();
    s.go_to(named(&s, "another"), 0, How::At(1.)).unwrap();
    edit(&mut s, &longer);
    assert_eq!((num(&s, "f", "transform2d.x"), kept(&s)), (300., should));
    s.undo(0).unwrap().unwrap();
    s.stop_reading();
    assert_eq!((seen(&s), num(&Store::load(&s.save()).unwrap(), "f", "transform2d.x")), (before, before.1));
    // Where a clip has it, what the constraints come to is saved; a text that is read alters nothing in that.
    let (p, a) = (named(&s, "p"), named(&s, "a"));
    edit(&mut s, &format!(r#"<edit><clip in="{p}" id="$k" name="grows" start="0" prop="size.w"><key t="0" value="20" easing="linear"/><key t="4" value="100"/></clip><link from="$k" to="{a}" rel="animates"/></edit>"#));
    s.set_playhead(p, 2.);
    let (stands, saved, written) = (seen(&s), s.save(), { s.go_to(n, 0, How::At(0.)).unwrap(); let w = s.save(); s.stop_reading(); w });
    s.go_to(n, 1, How::At(1.)).unwrap();
    assert!(seen(&s) != stands && s.save() == written);
    s.stop_reading();
    assert_eq!((seen(&s), s.save()), (stands, saved));
}

/// The same words, and numbers within 10 px: a distance leaves a way free, and a solve from another start ends a little along it. What a text or a try does here is 40 px and more.
fn alike(a: &str, b: &str) -> bool {
    let parts = |s: &str| s.split(|c: char| !(c.is_ascii_alphanumeric() || ".-#".contains(c))).map(str::to_owned).collect::<Vec<_>>();
    let (a, b) = (parts(a), parts(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 10.))
}

/// The same edits on a page that is read, with things tried on it, and on one that is not: what is written, what is told, and what is undone is the same.
#[test]
fn an_edit_comes_to_the_same_whether_someone_reads_or_not() {
    let mut seed = 11u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let (mut solved, mut turns) = (0, 0);
    for case in 0..40 {
        let make = || {
            let mut s = Store::new();
            let plan = iron_document::edit::plan(&s, r#"<edit><composition name="p" dims="2d"><let id="$w" name="wide" value="20"/><group name="g" x="0" y="0" size.w="100" size.h="100" layout.mode="stack_x" layout.gap="10"><rect name="a" w="{= $w.let.value}" h="20"/><rect id="$b" name="b" w="20" h="20"/></group>
                <rect id="$f" name="f" x="30" y="50" w="10" h="10"/><rect id="$h" name="h" x="60" y="90" w="10" h="10"/><group name="k" x="200" y="0"><rect id="$q" name="q" x="0" y="0" w="10" h="10"/></group><rect id="$e" name="e" x="200" y="30" w="10" h="10"/><constraint id="$j" name="c3" kind="distance" value="30"/><let name="other" value="0"/><constraint id="$c" name="c1" kind="distance" value="50"/><constraint id="$d" name="c2" kind="distance" value="50"/></composition></edit>"#, None).unwrap_or_else(|f| panic!("{}", f.message()));
            let rels = s.authored().next_relation_ids(6);
            let mut ops = plan.ops;
            for (id, c, to, role) in [(rels[4], "$j", "$q", "a"), (rels[5], "$j", "$e", "b"), (rels[0], "$c", "$b", "a"), (rels[1], "$c", "$f", "b"), (rels[2], "$d", "$f", "a"), (rels[3], "$d", "$h", "b")] {
                let data = [("role".to_owned(), Value::Str(role.into())), ("anchor".to_owned(), Value::Vec2([0., 0.]))].into();
                ops.push(Op::Link { rel: Relation { id, from: plan.aliases[c], to: plan.aliases[to], rel: RelKind::Constrains, data } });
            }
            s.apply(TransactionInput { label: "made".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
            edit(&mut s, "<edit><narrative id=\"$n\" name=\"a story\"/><write narrative=\"$n\">::view{show=p}\n\n:go[One.]{wide=60}\n\n:go[Two.]{h.x=200}\n\n:go[Three.]{other=4}</write></edit>");
            s
        };
        let (mut read, mut unread) = (make(), make());
        let n = named(&read, "a story");
        let ids = ["wide", "f", "h", "c1", "other", "b", "k", "e"].map(|k| named(&read, k));
        for turn in 0..20 {
            read.go_to(n, r(3) as i64, How::At([0.5, 1.][r(2)])).unwrap();
            if r(2) == 0 { hand(&mut read, &[("wide", "let.value", 20. + r(90) as f64)]); while !read.can_untry() && read.history().past().len() > unread.history().past().len() { read.undo(0); } }
            let v = 10. + r(60) as f64;
            let set = |i: usize, path: &str, v: Value| vec![Op::Set { id: ids[i], path: path.parse().unwrap(), slot: Slot::Const(v) }];
            let act = match r(11) { 6 if unread.history().past().len() <= 2 => 0, a => a };
            let ops = match act {
                0 => set(0, "let.value", Value::Number(v)),
                1 => set(1, "transform2d.x", Value::Number(v)),
                2 => set(1, "size.h", Value::Number(v)),
                3 => set(2, "name.text", Value::Str(format!("h{v}"))),
                9 => set(6, "transform2d.x", Value::Number(150. + v)),
                4 => set(3, "constraint.value", Value::Number(v)),
                5 => set(4, "let.value", Value::Number(v)),
                _ => vec![],
            };
            // What is told: what went wrong, and which wishes are not met by more than a hair.
            let say = |a: Result<Applied, Vec<ApplyError>>| match a {
                Ok(a) => format!("{:?}", a.solver.map(|s| (s.problems, s.unmet.into_iter().filter(|u| (u.requested - u.solved).abs() > 1e-3).map(|u| u.leaf).collect::<Vec<_>>())).unwrap_or_default()),
                Err(e) => format!("{e:?}"),
            };
            let act_on = |s: &mut Store| match act {
                6 => s.undo(0).map(say),
                7 => s.redo(0).map(say),
                10 => {
                    // What the text has moved is dragged from where it is seen, and may come to something else: these it leaves alone.
                    let k = ids[[7, 6][v as usize % 2]];
                    s.begin_gesture(&[k]);
                    s.preview(k, "transform2d.y".parse().unwrap(), Value::Number(v));
                    s.commit_gesture("a hand", Actor::Human, 0).map(say)
                }
                8 => Some(say(s.apply(TransactionInput { label: "exact".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: set(2, "transform2d.x", Value::Number(v)), exact: true }))),
                _ => Some(say(s.apply(TransactionInput { label: "a".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false }))),
            };
            let mut peer = Store::load(&serial::save(read.authored())).unwrap();
            let (a, b) = [&mut read, &mut unread].map(|s| {
                let told = act_on(s);
                solved += s.history().past().last().is_some_and(|t| !t.derived_ops.is_empty()) as usize;
                (told, serial::save(s.authored()))
            }).into();
            assert!(a.0 == b.0 && alike(&a.1, &b.1), "case {case}, turn {turn}, act {act}:\n{a:?}\n\nunread:\n{b:?}");
            if !matches!(act, 6 | 7) && peer.authored().version() != read.authored().version() {
                peer.replay_remote(read.history().past().last().unwrap(), &[]).unwrap();
                assert_eq!(serial::save(peer.authored()), a.1, "what a peer has of it");
            }
            turns += 1;
            // From here on they begin a hair apart.
            if a.1 != b.1 { break }
        }
        read.stop_reading();
        let seen = |s: &Store| format!("{:?}", [1, 2, 5, 7].map(|i| ["transform2d.x", "transform2d.y"].map(|l| s.resolved(ids[i], l.parse().unwrap()))));
        assert!(alike(&seen(&read), &seen(&unread)), "case {case}: {} {}", seen(&read), seen(&unread));
    }
    assert!(solved > 200 && turns > 250, "{solved} of {turns}");
}

// ---- A second reader, from the page: steps are a row of names, a change is a layer that comes across some of them and goes across others. ----

/// It comes from `from` up to `to`, and goes across `back`.
#[derive(Clone)]
struct Span { key: usize, from: usize, to: usize, back: Option<usize>, value: f64 }
type Spot = (u32, f64);
struct Try { at: Spot, values: BTreeMap<usize, f64>, over: Vec<usize>, fresh: bool }

const N: usize = 4; // three numbers, and a word that is one of ten

/// Slow, fast, slow.
fn eased(u: f64) -> f64 { let u = u.clamp(0., 1.); if u < 0.5 { 2. * u * u } else { 1. - (2. - 2. * u).powi(2) / 2. } }

impl Span {
    /// How much of it is left at `x` of its going.
    fn left(&self, x: f64) -> f64 {
        match self.back {
            Some(b) if self.key == N - 1 => if x > b as f64 { 0. } else { 1. },
            Some(b) => 1. - eased(x - b as f64),
            None => 1.,
        }
    }
    fn weight(&self, x: f64) -> f64 {
        if x <= self.from as f64 { return 0. }
        if self.key == N - 1 { self.left(x) } else { eased((x - self.from as f64) / (self.to - self.from) as f64) * self.left(x) }
    }
}

struct Page { steps: Vec<u32>, spans: Vec<Span> }

impl Page {
    /// The end of one step comes before the beginning of the next, though nothing lies between.
    fn before(&self, a: Spot, b: Spot) -> bool { let n = |s: Spot| self.steps.iter().position(|x| *x == s.0).map_or((0, 0.), |n| (n, s.1)); n(a) < n(b) }
    fn x(&self, at: Spot) -> f64 { self.steps.iter().position(|s| *s == at.0).map_or(0., |n| n as f64 + at.1) }
    fn top(&self, key: usize, x: f64) -> Option<&Span> { self.spans.iter().rev().find(|c| c.key == key && c.weight(x) > 0.) }
    /// Whether what was tried is still seen: not before its place, nor once a later change of the same is done, or the one it lies over has gone.
    fn lasts(&self, t: &Try, at: Spot) -> bool {
        let (then, x) = (self.x(t.at), self.x(at));
        !self.before(at, t.at) && t.over.iter().any(|&k| self.top(k, then).is_some())
            && t.values.keys().all(|&k| self.top(k, then).is_none_or(|c| c.left(x) > 0.) && !self.spans.iter().any(|c| c.key == k && c.from as f64 >= then && c.to as f64 <= x))
    }
    fn seen(&self, doc: &[f64; N], tries: &[Try], key: usize, x: f64) -> f64 {
        // What was tried stands in the place of the uppermost layer there.
        let mut layers: Vec<(f64, f64)> = Vec::new();
        let mut tried = tries.iter().rev().find_map(|t| Some((self.x(t.at), *t.values.get(&key)?)));
        let gone = tried.and_then(|(then, _)| self.top(key, then)).map(|c| c as *const Span);
        for c in self.spans.iter().filter(|c| c.key == key && Some(*c as *const Span) != gone) {
            if let Some((then, v)) = tried && c.from as f64 >= then {
                layers.push((v, self.top(key, then).map_or(1., |c| c.left(x) / c.left(then))));
                tried = None;
            }
            layers.push((c.value, c.weight(x)));
        }
        layers.extend(tried.map(|(then, v)| (v, self.top(key, then).map_or(1., |c| c.left(x) / c.left(then)))));
        layers.into_iter().fold(doc[key], |v, (to, w)| if key < N - 1 { v + (to - v) * w } else if w > 0. { to } else { v })
    }
    /// A step before the first comes, or goes.
    fn first(&mut self, new: Option<(u32, usize, f64)>) {
        let by = if new.is_some() { 1 } else { 0 };
        if new.is_none() { self.steps.remove(0); self.spans.remove(0); }
        let on = |n: &mut usize| if by == 1 { *n += 1 } else { *n -= 1 };
        for c in &mut self.spans { on(&mut c.from); on(&mut c.to); c.back.as_mut().map(on); }
        if let Some((id, key, value)) = new { self.steps.insert(0, id); self.spans.insert(0, Span { key, from: 0, to: 1, back: None, value }); }
    }
}

#[test]
fn whatever_is_done_it_is_what_a_second_reader_sees() {
    let mut seed = 7u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let leaf: facet::LeafPath = "let.value".parse().unwrap();
    let mut done = [0; 8];
    for case in 0..120 {
        // A story: steps, some with two in them.
        let total = 3 + r(4);
        let (mut text, mut page, mut n) = ("::view{show=p}".to_owned(), Page { steps: (0..total as u32).collect(), spans: vec![] }, 0);
        let mut other = total as u32;
        let say = |r: &mut dyn FnMut(usize) -> usize, from: usize, long: usize, spans: &mut Vec<Span>| {
            let mut to = from + long;
            let mut ends = String::new();
            if r(3) == 0 && to < total { to += 1 + r(total - to); ends += &format!("over=s{} ", to - 1) }
            let back = (r(3) == 0 && to < total).then(|| to + r(total - to));
            if let Some(b) = back { ends += &format!("until=s{b} ") }
            let first = r(N);
            let mut said = String::new();
            for key in [first, (first + 1 + r(N - 1)) % N].into_iter().take(1 + r(2)) {
                let value = r(10) as f64;
                said += &if key < N - 1 { format!("k{key}={value} ") } else { format!("k{key}=w{value} ") };
                spans.push(Span { key, from, to, back, value });
            }
            said + &ends
        };
        while n < total {
            if r(3) == 0 && n + 2 <= total {
                let outer = say(&mut r, n, 2, &mut page.spans);
                let (a, b) = (say(&mut r, n, 1, &mut page.spans), say(&mut r, n + 1, 1, &mut page.spans));
                text += &format!("\n\n:go[o :go[a]{{{a}as=s{n}}} and :go[b]{{{b}as=s{}}} o]{{{}}}", n + 1, outer.trim_end());
                n += 2;
            } else {
                let a = say(&mut r, n, 1, &mut page.spans);
                text += &format!("\n\n:go[a]{{{a}as=s{n}}}");
                n += 1;
            }
        }
        let mut doc = [1., 2., 3., 0.];
        let mut s = Store::new();
        edit(&mut s, &format!(r##"<edit><composition id="$c" name="p" dims="2d"><let name="k0" value="1"/><let name="k1" value="2"/><let name="k2" value="3"/><let name="k3" value="w0"/></composition><narrative id="$n" name="a story"/><write narrative="$n">{text}</write></edit>"##));
        assert!(line::story(s.tree(), named(&s, "a story")).steps.iter().all(|s| s.errors.is_empty()), "{text}");
        let (story, ids) = (named(&s, "a story"), [0, 1, 2, 3].map(|k| named(&s, &format!("k{k}"))));
        let value = |key: usize, v: f64| if key < N - 1 { Value::Number(v) } else { Value::Str(format!("w{v}")) };
        let (mut at, mut tries): (Spot, _) = ((0, 0.), Vec::<Try>::new());
        // What undo and redo bring back: the values, and a step that came.
        type Past = Vec<([f64; N], Option<(u32, usize, f64)>)>;
        let (mut past, mut future) = (Past::new(), Past::new());
        s.go_to(story, 0, How::At(0.)).unwrap();
        for _ in 0..25 {
            let act = r(8);
            done[act] += 1;
            let walk = |s: &mut Store, page: &Page, tries: &mut Vec<Try>, r: &mut dyn FnMut(usize) -> usize| -> Spot {
                let (n, far) = (r(page.steps.len()), [0., 0.25, 0.5, 1.][r(4)]);
                s.go_to(story, n as i64, How::At(far)).unwrap();
                let at = (page.steps[n], far);
                tries.retain(|t| page.lasts(t, at));
                at
            };
            match act {
                0 | 1 => at = walk(&mut s, &page, &mut tries, &mut r),
                // The line gets a step before the first, by an agent.
                6 => {
                    let new = (other, r(N), r(10) as f64);
                    other += 1;
                    let view = narrative::blocks(s.tree(), story)[0].0;
                    edit(&mut s, &format!("<edit><write narrative=\"{story}\" after=\"{view}\">:go[new]{{k{}={}{}}}</write></edit>", new.1, if new.1 < N - 1 { "" } else { "w" }, new.2));
                    past.push((doc, Some(new)));
                    future.clear();
                    page.first(Some(new));
                }
                // One action on one or two things. While it goes on, the reader goes somewhere.
                2 | 3 | 7 => {
                    let first = r(N);
                    let values: BTreeMap<usize, f64> = [first, (first + 1 + r(N - 1)) % N].into_iter().take(1 + r(2)).map(|k| (k, r(10) as f64)).collect();
                    let mut over: Vec<usize> = values.keys().copied().filter(|&k| page.top(k, page.x(at)).is_some()).collect();
                    over.extend(tries.iter().filter(|t| values.keys().any(|k| t.values.contains_key(k))).flat_map(|t| t.over.iter().copied()));
                    let tried = !over.is_empty();
                    let began = at;
                    if act == 7 { s.begin_gesture(&values.keys().map(|k| ids[*k]).collect::<Vec<_>>()); }
                    for (&k, &v) in &values { s.preview(ids[k], leaf, value(k, v)); }
                    if act == 7 { at = walk(&mut s, &page, &mut tries, &mut r); }
                    let saved = s.commit_gesture("a hand", Actor::Human, 0).is_some();
                    if tried {
                        assert!(!saved);
                        tries.push(Try { at: began, values, over, fresh: true });
                    } else if values.iter().any(|(&k, &v)| doc[k] != v) {
                        assert!(saved);
                        past.push((doc, None)); future.clear();
                        for (k, v) in values { doc[k] = v }
                        tries.iter_mut().for_each(|t| t.fresh = false);
                    }
                }
                // An agent writes beneath.
                4 => {
                    let (k, v) = (r(N), r(10) as f64);
                    if doc[k] != v {
                        past.push((doc, None)); future.clear();
                        doc[k] = v;
                        s.apply(TransactionInput { label: "agent".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: ids[k], path: leaf, slot: Slot::Const(value(k, v)) }], exact: false }).unwrap();
                    }
                }
                _ => {
                    let own = tries.iter().rposition(|t| t.fresh);
                    assert_eq!(s.untry(), own.is_some());
                    if let Some(i) = own { tries.remove(i); }
                    else if r(3) == 0 && let Some((d, step)) = future.pop() {
                        past.push((doc, step));
                        doc = d;
                        s.redo(0).unwrap().unwrap();
                        if step.is_some() { page.first(step); }
                        tries.iter_mut().for_each(|t| t.fresh = false);
                    } else if let Some((d, step)) = past.pop() {
                        future.push((doc, step));
                        doc = d;
                        s.undo(0).unwrap().unwrap();
                        if step.is_some() { page.first(None); }
                    }
                }
            }
            tries.retain(|t| page.lasts(t, at));
            for k in 0..N {
                let (seen, should) = (s.resolved(ids[k], leaf).unwrap(), page.seen(&doc, &tries, k, page.x(at)));
                let same = if k < N - 1 { (seen.as_f64().unwrap() - should).abs() < 1e-9 } else { seen == value(k, should) };
                assert!(same, "case {case} at {at:?}, after {act}: k{k} is {seen:?}, not {should}\n{text}\n{:?} {:?}", tries.iter().map(|t| (t.at, &t.values, &t.over)).collect::<Vec<_>>(), page.steps);
            }
        }
        s.stop_reading();
        assert_eq!([0, 1, 2, 3].map(|k| s.resolved(ids[k], leaf).unwrap()), [0, 1, 2, 3].map(|k| value(k, doc[k])));
    }
    assert!(done.iter().all(|n| *n > 100), "{done:?}");
}
