//! What a person does while a text is read (plans/specs/steps-in-the-document.md §4–6): what they change where the text has set it is tried and not
//! saved, one action has one outcome, undo goes by what they did last, and the time of a page is worked out and never written.
//! The last test compares it all with a second reader, written from the page and not from the code.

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
    s.read_to(n, 1, How::At(1.)).unwrap();
    assert_eq!(own(&s), [2., 2., 2.], "what a page shows goes with it");
    // Someone puts one that is shown in it elsewhere, and what that shows goes with that.
    s.set_playhead(b, 1.);
    assert_eq!(own(&s), [2., 1., 1.]);
    s.read_to(n, 2, How::At(0.5)).unwrap();
    assert_eq!(own(&s), [2.5, 1., 1.], "no later step says anything of it");
    s.set_playhead(a, 0.25);
    assert_eq!(own(&s), [0.25, 1., 1.]);
    s.read_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(own(&s), [0., 0., 0.], "back, before it was tried");
    s.stop_reading();
    assert_eq!(own(&s), mine, "as if no one had read");
}

#[test]
fn a_clock_that_is_made_while_a_text_says_the_time_has_the_page_s_own() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}");
    s.read_to(n, 0, How::At(1.)).unwrap();
    let a = named(&s, "A");
    let k = s.ensure_clock(a).unwrap();
    assert_eq!((times(&s)[0], s.resolved(k, "clock.t".parse().unwrap())), (2., Some(Value::Number(2.))));
    s.stop_reading();
    assert_eq!((times(&s)[0], falls(&s)[0], clocks(&s)[0]), (0., 0., Some(0.)));
}

#[test]
fn a_ruler_that_is_dragged_shows_where_it_is_and_lets_go_with_esc() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}\n\n:go[Three.]{time=3}");
    s.read_to(n, 0, How::At(1.)).unwrap();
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
    s.play(a, true).unwrap();
    s.advance(1.);
    s.read_to(n, 0, How::At(1.)).unwrap();
    s.advance(2.);
    assert_eq!(times(&s), [2.; 3], "it does not run by itself while the text says its time");
    s.play(a, true).unwrap();
    s.advance(3.);
    s.advance(3.5);
    let t = times(&s);
    assert!(t[0] > 2.4 && falls(&s) == t, "{t:?}");
    assert!(!s.untry(), "to play is no change to take back");
    s.play(a, false).unwrap();
    s.advance(4.);
    assert_eq!(times(&s), t);
    // A hand puts it elsewhere while it plays: it goes on from there, and stops at the end.
    let on = |s: &Store| s.resolved(s.clock_of(a).unwrap(), "clock.playing".parse().unwrap());
    s.play(a, true).unwrap();
    s.set_playhead(a, 3.);
    s.advance(4.5);
    assert_eq!((times(&s), on(&s)), ([3.5; 3], Some(Value::Bool(true))));
    s.advance(9.);
    assert_eq!((times(&s), on(&s)), ([4.; 3], Some(Value::Bool(false))));
    s.stop_reading();
    assert_eq!((times(&s)[0], s.save()), (0.5, was));
    s.advance(10.);
    assert_eq!(times(&s)[0], 1.5, "and goes on as it did");
}

#[test]
fn an_edit_that_moves_the_time_of_a_page_that_is_read_is_one_transaction() {
    let (mut s, n) = pages("::view{show=A}\n\n:go[Two.]{time=2}\n\n:go[Three.]{pitchA=9}");
    s.read_to(n, 1, How::At(1.)).unwrap();
    let block = narrative::blocks(s.tree(), n)[1].0;
    edit(&mut s, &format!(r#"<edit><rewrite block="{block}">:go[Two.]{{time=4}}</rewrite></edit>"#));
    assert_eq!((times(&s), falls(&s), num(&s, "pitchA", "let.value")), ([4.; 3], [4.; 3], 9.));
    s.undo(0).unwrap().unwrap();
    assert_eq!((times(&s), falls(&s)), ([2.; 3], [2.; 3]));
    s.redo(0).unwrap().unwrap();
    assert_eq!((times(&s), falls(&s)), ([4.; 3], [4.; 3]));
}

#[test]
fn one_action_is_tried_whole_or_saved_whole() {
    let (mut s, n) = pages("::view{show=C}\n\n:go[One.]{rC.x=40}\n\n:go[Two.]{pitchC=9}\n\n:go[Three.]{rC.x=60}");
    s.read_to(n, 0, How::At(1.)).unwrap();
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
    s.read_to(n, 1, How::At(1.)).unwrap();
    assert_eq!(at(&s), (7., 9., 9.), "a step that says nothing of it leaves it");
    s.read_to(n, 2, How::At(0.5)).unwrap();
    assert_eq!(at(&s), (33.5, 9., 9.), "a later one takes it from there");
    s.read_to(n, 2, How::At(1.)).unwrap();
    assert_eq!(at(&s), (60., 9., 9.), "and ends what was tried of it, but not another");
    s.read_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(at(&s), (40., 9., 2.), "back at the place of the second");
    s.read_to(n, 0, How::At(0.5)).unwrap();
    assert_eq!(at(&s), (20., 10., 2.), "and before it");
    s.read_to(n, 0, How::At(1.)).unwrap();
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
    s.read_to(n, 0, How::At(0.5)).unwrap();
    assert_eq!(num(&s, "rC", "transform2d.y"), 25., "half way from where the clip has it");
    s.play(c, true).unwrap();
    s.advance(1.);
    s.advance(2.);
    assert_eq!((times(&s)[2], num(&s, "rC", "transform2d.y")), (3., 37.5), "which goes on beneath");
    // An engine is on until a step; someone turns it off and on.
    let text = "::view{show=springs}\n\n:go[On.]{running=true until=off}\n\n:go[Look.]{}\n\n:go[Off.]{as=off}\n\n:go[After.]{}";
    let mut s = Store::new();
    edit(&mut s, &format!(r##"<edit><composition id="$c" name="springs" dims="2d"><let name="running" value="false"/></composition><narrative id="$n" name="a story"/><write narrative="$n">{text}</write></edit>"##));
    let n = named(&s, "a story");
    let (run, v): (_, facet::LeafPath) = (named(&s, "running"), "let.value".parse().unwrap());
    s.read_to(n, 0, How::At(1.)).unwrap();
    for on in [false, true] {
        s.set_through_handle(run, v, Value::Bool(on), "switch", Actor::Human, 0).unwrap();
        assert_eq!(read(&s, "running", "let.value"), Value::Bool(on));
    }
    s.read_to(n, 1, How::At(1.)).unwrap();
    assert_eq!(read(&s, "running", "let.value"), Value::Bool(true));
    s.read_to(n, 2, How::At(1.)).unwrap();
    assert_eq!(read(&s, "running", "let.value"), Value::Bool(false), "it stops where the text has it stop");
    s.set_through_handle(run, v, Value::Bool(true), "switch", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(read(&s, "running", "let.value"), Value::Bool(true), "the text says nothing of it here");
}

// ---- A second reader: a step is a line of leaf places, a change a span on it, and what is seen is mixed from the bottom. ----

struct Span { key: usize, from: usize, to: usize, value: f64, back: bool }
struct Try { at: (usize, f64), values: BTreeMap<usize, f64>, fresh: bool }

const N: usize = 4; // three numbers, and a word that is one of ten

fn naive(doc: &[f64; N], spans: &[Span], tries: &[Try], key: usize, x: f64) -> f64 {
    let mine = tries.iter().rev().find_map(|t| Some((t.at.0 as f64 + t.at.1, *t.values.get(&key)?)));
    let (mut v, mut tried) = (doc[key], mine);
    for s in spans.iter().filter(|s| s.key == key && (s.from as f64) < x) {
        if let Some((at, t)) = tried && s.from as f64 >= at { v = t; tried = None; }
        let u = ((x - s.from as f64) / (s.to - s.from) as f64).min(1.);
        // Slow, fast, slow.
        let w = if u < 0.5 { 2. * u * u } else { 1. - (2. - 2. * u).powi(2) / 2. };
        if key < N - 1 { v += (s.value - v) * w } else if !s.back || u < 1. { v = s.value }
    }
    tried.map_or(v, |(_, t)| t)
}

#[test]
fn whatever_is_done_it_is_what_a_second_reader_sees() {
    let mut seed = 7u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let leaf: facet::LeafPath = "let.value".parse().unwrap();
    let mut done = [0; 6];
    for case in 0..120 {
        // A story: steps, some with two in them.
        let (mut text, mut spans, mut n) = ("::view{show=p}".to_owned(), Vec::<Span>::new(), 0);
        let total = 3 + r(4);
        let say = |r: &mut dyn FnMut(usize) -> usize, from: usize, long: usize, last: usize, spans: &mut Vec<Span>| {
            let mut said = String::new();
            let until = (r(3) == 0 && from + long < last).then(|| from + long + 1 + r(last - from - long));
            let first = r(N);
            for key in [first, (first + 1 + r(N - 1)) % N].into_iter().take(1 + r(2)) {
                let value = r(10) as f64;
                said += &if key < N - 1 { format!("k{key}={value} ") } else { format!("k{key}=w{value} ") };
                spans.push(Span { key, from, to: until.unwrap_or(from + long), value, back: until.is_some() });
            }
            if let Some(u) = until { said += &format!("until=s{} ", u - 1) }
            said
        };
        while n < total {
            if r(3) == 0 && n + 2 <= total {
                let outer = say(&mut r, n, 2, total, &mut spans);
                let (a, b) = (say(&mut r, n, 1, total, &mut spans), say(&mut r, n + 1, 1, total, &mut spans));
                text += &format!("\n\n:go[o :go[a]{{{a}as=s{n}}} and :go[b]{{{b}as=s{}}} o]{{{}}}", n + 1, outer.trim_end());
                n += 2;
            } else {
                let a = say(&mut r, n, 1, total, &mut spans);
                text += &format!("\n\n:go[a]{{{a}as=s{n}}}");
                n += 1;
            }
        }
        let mut doc = [1., 2., 3., 0.];
        let mut s = Store::new();
        edit(&mut s, &format!(r##"<edit><composition id="$c" name="p" dims="2d"><let name="k0" value="1"/><let name="k1" value="2"/><let name="k2" value="3"/><let name="k3" value="w0"/></composition><narrative id="$n" name="a story"/><write narrative="$n">{text}</write></edit>"##));
        let (story, ids) = (named(&s, "a story"), [0, 1, 2, 3].map(|k| named(&s, &format!("k{k}"))));
        let value = |key: usize, v: f64| if key < N - 1 { Value::Number(v) } else { Value::Str(format!("w{v}")) };
        let (mut at, mut tries, mut past, mut future) = ((0, 0.), Vec::<Try>::new(), Vec::<[f64; N]>::new(), Vec::<[f64; N]>::new());
        s.read_to(story, 0, How::At(0.)).unwrap();
        for _ in 0..25 {
            let x = |p: (usize, f64)| p.0 as f64 + p.1;
            let act = r(6);
            done[act] += 1;
            match act {
                // Go somewhere.
                0 | 1 => {
                    at = (r(total), [0., 0.25, 0.5, 1.][r(4)]);
                    s.read_to(story, at.0 as i64, How::At(at.1)).unwrap();
                    tries.retain(|t| t.at <= at && !spans.iter().any(|c| t.values.contains_key(&c.key) && c.to as f64 <= x(at) && if (c.from as f64) < x(t.at) { c.key == N - 1 && c.back && c.to as f64 > x(t.at) } else { true }));
                }
                // One action on one or two things.
                2 | 3 => {
                    let first = r(N);
                    let values: BTreeMap<usize, f64> = [first, (first + 1 + r(N - 1)) % N].into_iter().take(1 + r(2)).map(|k| (k, r(10) as f64)).collect();
                    let set = |k: usize| tries.iter().any(|t| t.values.contains_key(&k)) || spans.iter().any(|c| c.key == k && (c.from as f64) < x(at) && !(k == N - 1 && c.back && c.to as f64 <= x(at)));
                    let tried = values.keys().any(|&k| set(k));
                    for (&k, &v) in &values { s.preview(ids[k], leaf, value(k, v)); }
                    let saved = s.commit_gesture("a hand", Actor::Human, 0).is_some();
                    if tried {
                        assert!(!saved);
                        tries.push(Try { at, values, fresh: true });
                    } else if values.iter().any(|(&k, &v)| doc[k] != v) {
                        assert!(saved);
                        past.push(doc); future.clear();
                        for (k, v) in values { doc[k] = v }
                        tries.iter_mut().for_each(|t| t.fresh = false);
                    }
                }
                // An agent writes beneath.
                4 => {
                    let (k, v) = (r(N), r(10) as f64);
                    if doc[k] != v {
                        past.push(doc); future.clear();
                        doc[k] = v;
                        s.apply(TransactionInput { label: "agent".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: ids[k], path: leaf, slot: Slot::Const(value(k, v)) }], exact: false }).unwrap();
                    }
                }
                _ => {
                    let own = tries.iter().rposition(|t| t.fresh);
                    assert_eq!(s.untry(), own.is_some());
                    if let Some(i) = own { tries.remove(i); }
                    else if r(3) == 0 && let Some(d) = future.pop() { past.push(doc); doc = d; s.redo(0).unwrap().unwrap(); }
                    else if let Some(d) = past.pop() { future.push(doc); doc = d; s.undo(0).unwrap().unwrap(); }
                }
            }
            for k in 0..N {
                let (seen, should) = (s.resolved(ids[k], leaf).unwrap(), naive(&doc, &spans, &tries, k, x(at)));
                let same = if k < N - 1 { (seen.as_f64().unwrap() - should).abs() < 1e-9 } else { seen == value(k, should) };
                assert!(same, "case {case} at {at:?}, after {act}: k{k} is {seen:?}, not {should}\n{text}");
            }
        }
        s.stop_reading();
        assert_eq!([0, 1, 2, 3].map(|k| s.resolved(ids[k], leaf).unwrap()), [0, 1, 2, 3].map(|k| value(k, doc[k])));
    }
    assert!(done.iter().all(|n| *n > 100), "{done:?}");
}
