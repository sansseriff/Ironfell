//! Lines of steps, and the texts that speak of them (plans/specs/steps-in-the-document.md §1, §2): what a line comes to, held against a second reader
//! that is written from the page; words that change links and nothing else; and a text that is read out and written again.

use crate::page::Count;
use iron_document::facet::{self, LeafStruct};
use iron_document::line::{self, Form};
use iron_document::narrative::{self, BlockContent, Edit};
use iron_document::reading::How;
use iron_document::*;

fn write(s: &mut Store, xml: &str) -> Result<Vec<String>, String> {
    let (tx, plan) = iron_document::edit::transaction(s, xml, "t", Actor::Model)?;
    s.apply(tx).map_err(|e| format!("{e:?}"))?;
    Ok(plan.summary)
}
fn apply(s: &mut Store, ops: Vec<Op>) -> Result<(), String> {
    s.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }).map(drop).map_err(|e| format!("{e:?}"))
}
fn ty(n: &str) -> TypeId { TypeId::lookup(n).unwrap() }
fn to(n: Option<NodeId>) -> Slot { Slot::Const(Value::Ref(n.unwrap_or("#0".parse().unwrap()))) }
fn name_of(s: &Store, n: NodeId) -> String { s.tree().get::<facet::Name>(n).and_then(|n| n.text.constant()).and_then(Value::as_str).unwrap_or_default().to_owned() }
fn named(s: &Store, name: &str) -> NodeId { s.tree().live_nodes().find(|n| name_of(s, n.id) == name).unwrap_or_else(|| panic!("no {name}")).id }

/// A page with three numbers, a word, and a rect that a clip takes from 0 to 100 in 4 s; and a text about it.
fn scene(text: &str) -> (Store, NodeId) {
    let mut s = Store::new();
    write(&mut s, &format!(r##"<edit><composition id="$c" name="p" dims="2d"><let name="k0" value="1"/><let name="k1" value="2"/><let name="k2" value="0" pace="2"/><let name="k3" value="w0"/><rect id="$r" name="r" x="0" y="0" w="1" h="1"/></composition>
        <composition name="q" dims="2d"><let name="z" value="1"/></composition>
        <clip in="$c" id="$k" name="fall" start="0" prop="transform2d.y"><key t="0" value="0" easing="linear"/><key t="4" value="100"/></clip><link from="$k" to="$r" rel="animates"/>
        <narrative id="$n" name="a story"/><write narrative="$n">{text}</write></edit>"##)).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let n = named(&s, "a story");
    (s, n)
}

// ---- a second reader of lines ------------------------------------------------

struct Leaf2 { id: NodeId, cut: bool, page: Option<NodeId>, focus: String }
struct Layer { key: usize, comes: (usize, usize), goes: Option<(usize, usize)>, value: Value }
const LEAVES: [(&str, &str); 5] = [("k0", "let.value"), ("k1", "let.value"), ("k2", "let.value"), ("k3", "let.value"), ("r", "transform2d.y")];

/// The innermost steps in `n`, in order.
fn leaves(s: &Store, n: NodeId) -> Vec<NodeId> {
    let inner: Vec<NodeId> = s.tree().children(n).iter().copied().filter(|c| s.tree().live(*c).unwrap().ty == ty("step")).collect();
    if inner.is_empty() { vec![n] } else { inner.into_iter().flat_map(|c| leaves(s, c)).collect() }
}
fn points(slot: &Slot) -> Option<NodeId> { match slot.constant() { Some(Value::Ref(n)) if n.to_string() != "#0" => Some(*n), _ => None } }

/// What a line says, straight from its nodes; and how many of its changes can do nothing.
fn plain(s: &Store, line: NodeId, ids: &[NodeId; 5]) -> (Vec<Leaf2>, Vec<Layer>, usize) {
    let doc = s.tree();
    if doc.children(line).is_empty() { return (vec![], vec![], 0) }
    // Each step is about the page that was turned to last, itself or one before it, whether that is around it or beside it; and looks at what it says, or the next around it that says so.
    let own = |id: NodeId| doc.get::<facet::Step>(id).unwrap();
    let mut last = None;
    let page: std::collections::BTreeMap<NodeId, Option<NodeId>> = line::steps_in(doc, line).into_iter().map(|id| { last = points(&own(id).page).or(last); (id, last) }).collect();
    let focus = |id: NodeId| { let mut n = id; loop { match own(n).focus.constant() { Some(Value::Str(f)) if !f.is_empty() => return f.clone(), _ => n = doc.parent_of(n).unwrap() } if n == line { return String::new() } } };
    let row: Vec<Leaf2> = leaves(s, line).into_iter().map(|id| Leaf2 { id, cut: points(&own(id).page).is_some(), page: page[&id], focus: focus(id) }).collect();
    let span = |step: NodeId| -> Option<(usize, usize)> {
        if !doc.is_live(step) || doc.top_root(step) != Some(line) || step == line { return None }
        let at: Vec<usize> = leaves(s, step).iter().map(|l| row.iter().position(|r| r.id == *l).unwrap()).collect();
        Some((at[0], *at.last().unwrap()))
    };
    let (mut layers, mut broken) = (vec![], 0);
    // Those of a step before those of the steps in it.
    let all: Vec<NodeId> = line::steps_in(doc, line).into_iter().flat_map(|s| doc.children(s).to_vec()).collect();
    for n in all {
        let Some(c) = doc.get::<facet::Change>(n) else { continue };
        let of = points(&c.of).unwrap();
        let mine = span(doc.parent_of(n).unwrap()).unwrap();
        let mut comes = mine;
        let mut good = true;
        if let Some(o) = points(&c.over).filter(|o| Some(*o) != doc.parent_of(n)) {
            match span(o) { Some(o) if o.0 > mine.1 => comes.1 = o.1, _ => good = false }
        }
        let mut goes = None;
        if let (true, Some(u)) = (good, points(&c.until)) {
            match span(u) { Some(u) if u.0 > comes.1 => goes = Some(u), _ => good = false }
        }
        if !good { broken += 1; continue }
        layers.push(Layer { key: ids.iter().position(|i| *i == of).unwrap(), comes, goes, value: c.value.constant().unwrap().clone() });
    }
    (row, layers, broken)
}

/// How far one is across a span of steps, by a reader who is `far` through step `n`. Steps that go to a page take no time.
fn across(row: &[Leaf2], span: (usize, usize), (n, far): (usize, f64)) -> f64 {
    if n < span.0 || n == span.0 && far == 0. && !row[n].cut { return 0. }
    if n > span.1 { return 1. }
    let long = |r: &[Leaf2]| r.iter().filter(|l| !l.cut).count() as f64;
    let whole = long(&row[span.0..=span.1]);
    if whole == 0. { 1. } else { (long(&row[span.0..n]) + if row[n].cut { 0. } else { far }) / whole }
}

fn is(row: &[Leaf2], layers: &[Layer], key: usize, beneath: Value, at: (usize, f64)) -> Value {
    let slow = |u: f64| if key == 2 { u } else if u < 0.5 { 2. * u * u } else { 1. - 2. * (1. - u) * (1. - u) };
    layers.iter().filter(|l| l.key == key).fold(beneath, |v, l| {
        let (come, gone) = (across(row, l.comes, at), l.goes.map_or(0., |g| across(row, g, at)));
        let begun = |s: (usize, usize)| at.0 > s.0 || at.0 == s.0 && (at.1 > 0. || row[s.0].cut);
        match (&v, &l.value) {
            (Value::Number(a), Value::Number(b)) => Value::Number(a + (b - a) * slow(come) * (1. - slow(gone))),
            _ => if begun(l.comes) && !l.goes.is_some_and(begun) { l.value.clone() } else { v },
        }
    })
}

/// Where one stands who was `far` through a step, now: in it, whatever is in it by now, or else at the end of the last before it that is there. `None`: at none.
fn stands(s: &Store, row: &[Leaf2], line: NodeId, (step, far, before): &(NodeId, f64, Vec<NodeId>)) -> Option<(usize, f64)> {
    let span = |n: NodeId| (s.tree().is_live(n) && s.tree().top_root(n) == Some(line)).then(|| leaves(s, n).iter().map(|l| row.iter().position(|r| r.id == *l).unwrap()).collect::<Vec<_>>());
    let (all, far) = span(*step).map(|a| (a, *far)).or_else(|| before.iter().rev().find_map(|b| span(*b)).map(|a| (a, 1.)))?;
    let last = *all.last().unwrap();
    if far >= 1. || all.len() == 1 { return Some((last, if row[last].cut { 1. } else { far })) }
    let mut left = far * all.iter().filter(|n| !row[**n].cut).count() as f64;
    let mut at = (all[0], 0.);
    for n in all {
        if row[n].cut { if left >= 0. { at = (n, 1.) } continue }
        if left >= 0. { at = (n, left.min(1.)) }
        left -= 1.;
    }
    Some(at)
}

#[test]
fn a_line_comes_to_what_a_second_reader_makes_of_it() {
    let mut seed = 11u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let (mut left_out, mut nested, mut looked, mut stays) = (0, 0, 0, 0);
    for case in 0..50 {
        let (mut s, text) = scene("Words.");
        let ids = LEAVES.map(|(n, _)| named(&s, n));
        let (page, both) = (named(&s, "p"), [named(&s, "p"), named(&s, "q")]);
        // The line of the text, and another, with a step of its own.
        let [line, other, foreign] = s.tree().next_ids(3).try_into().unwrap();
        let step = |id, parent, order, page: Option<NodeId>, focus: String| Op::Create { id, ty: ty("step"), parent: Some(parent), order, facets: vec![facet::Step { page: to(page), focus: Slot::Const(Value::Str(focus)) }.wrap()] };
        let root = |id, k| Op::Create { id, ty: ty("line"), parent: None, order: (0..k).fold(OrderKey::after(&s.tree().live(s.tree().last_root().unwrap()).unwrap().order), |o, _| OrderKey::after(&o)), facets: vec![] };
        let ops = vec![root(line, 0), root(other, 1), step(foreign, other, OrderKey::first(), None, String::new()), Op::AddFacet { id: text, facet: facet::Narrative { line: to(Some(line)) }.wrap() }];
        apply(&mut s, ops).unwrap();
        s.set_playhead(page, r(5) as f64);
        let mut reader: Option<(NodeId, f64, Vec<NodeId>)> = None;
        for turn in 0..14 {
            let doc = s.tree();
            let steps = line::steps_in(doc, line);
            let mut any: Vec<NodeId> = steps.clone();
            any.push(foreign);
            any.extend(doc.nodes().filter(|n| !n.is_live() && n.ty == ty("step")).map(|n| n.id));
            let changes: Vec<NodeId> = doc.descendants(line).into_iter().filter(|n| doc.get::<facet::Change>(*n).is_some()).collect();
            let place = |r: &mut dyn FnMut(usize) -> usize, parent: NodeId| {
                let all = doc.children(parent);
                let i = r(all.len() + 1);
                let key = |i: usize| all.get(i).map(|k| doc.order_of(*k).unwrap());
                OrderKey::between(i.checked_sub(1).and_then(key), key(i)).unwrap()
            };
            let act = if turn < 3 { 0 } else { r(8) };
            let ops: Vec<Op> = match act {
                0 | 1 => {
                    let parent = if steps.is_empty() || r(2) == 0 { line } else { steps[r(steps.len())] };
                    nested += (parent != line) as usize;
                    let cut = (r(4) == 0).then(|| both[r(2)]);
                    vec![step(doc.next_id(), parent, place(&mut r, parent), cut, if r(4) == 0 { ids[r(5)].to_string() } else { String::new() })]
                }
                2 | 3 if !steps.is_empty() => {
                    let (parent, key) = (steps[r(steps.len())], r(5));
                    let mut c = facet::Change::default();
                    c.of = to(Some(ids[key]));
                    c.prop = Slot::Const(Value::Str(LEAVES[key].1.into()));
                    c.value = Slot::Const(if key == 3 { Value::Str(format!("w{}", r(9))) } else { Value::Number(r(10) as f64) });
                    if r(3) == 0 { c.over = to(Some(any[r(any.len())])) }
                    if r(3) == 0 { c.until = to(Some(any[r(any.len())])) }
                    vec![Op::Create { id: doc.next_id(), ty: ty("change"), parent: Some(parent), order: place(&mut r, parent), facets: vec![c.wrap()] }]
                }
                4 if !changes.is_empty() => vec![Op::Set { id: changes[r(changes.len())], path: ["change.over", "change.until"][r(2)].parse().unwrap(), slot: to((r(3) > 0).then(|| any[r(any.len())])) }],
                5 if !steps.is_empty() => {
                    let parent = if r(2) == 0 { line } else { steps[r(steps.len())] };
                    vec![Op::Reparent { id: steps[r(steps.len())], parent: Some(parent), order: place(&mut r, parent) }]
                }
                6 if steps.len() > 2 => vec![Op::Delete { id: steps[r(steps.len())] }],
                _ => { if r(2) == 0 { s.undo(0); } else { s.redo(0); } vec![] }
            };
            // Into itself it does not go.
            let _ = apply(&mut s, ops);
            let (row, layers, broken) = plain(&s, line, &ids);
            left_out += broken;
            let story = line::story(s.tree(), text);
            assert_eq!(story.steps.iter().map(|s| (s.id, s.cut, s.page, &s.focus)).collect::<Vec<_>>(), row.iter().map(|l| (l.id, l.cut, l.page, &l.focus)).collect::<Vec<_>>());
            assert_eq!((story.changes.len(), story.steps.iter().map(|s| s.errors.len()).sum::<usize>()), (layers.len(), broken), "each that can do nothing is told, and no other");
            let look = |s: &Store| [0, 1, 2, 3, 4].map(|k| s.resolved(ids[k], LEAVES[k].1.parse().unwrap()).unwrap());
            let stayed = look(&s);
            s.stop_reading();
            let under = [0, 1, 2, 3, 4].map(|k| s.resolved(ids[k], LEAVES[k].1.parse().unwrap()).unwrap());
            // Who was reading all along sees it where they are now.
            if let Some(at) = reader.as_ref().map(|w| stands(&s, &row, line, w)) {
                for k in 0..5 {
                    let should = at.map_or(under[k].clone(), |at| is(&row, &layers, k, under[k].clone(), at));
                    let same = match (&stayed[k], &should) { (Value::Number(a), Value::Number(b)) => (a - b).abs() < 1e-9, (a, b) => a == b };
                    assert!(same, "case {case}, turn {turn}, act {act}, who stays at {reader:?}, now {at:?}: {} is {:?}, not {should:?}\n{}", LEAVES[k].0, stayed[k], narrative::to_markdown(s.tree(), text, Form::View));
                    stays += 1;
                }
            }
            for (n, l) in row.iter().enumerate() {
                for far in [0., 0.3, 1.] {
                    s.read_to(text, Some(l.id), How::At(far)).unwrap();
                    looked += 1;
                    for k in 0..5 {
                        let (seen, should) = (s.resolved(ids[k], LEAVES[k].1.parse().unwrap()).unwrap(), is(&row, &layers, k, under[k].clone(), (n, if l.cut { 1. } else { far })));
                        let same = match (&seen, &should) { (Value::Number(a), Value::Number(b)) => (a - b).abs() < 1e-9, (a, b) => a == b };
                        assert!(same, "case {case}, turn {turn}, act {act}, step {n} at {far}: {} is {seen:?}, not {should:?}\n{}", LEAVES[k].0, narrative::to_markdown(s.tree(), text, Form::View));
                    }
                }
            }
            let n = r(row.len().max(1));
            reader = row.get(n).map(|l| (l.id, if l.cut { 1. } else { [0., 0.3, 1.][r(3)] }, row[..n].iter().map(|l| l.id).collect()));
            if let Some((step, far, _)) = &reader { s.read_to(text, Some(*step), How::At(*far)).unwrap(); }
        }
    }
    assert!(left_out > 100 && nested > 50 && looked > 3000 && stays > 2000, "{left_out} {nested} {looked} {stays}");
}

// ---- words and steps ---------------------------------------------------------

fn told(s: &Store, n: NodeId) -> String { narrative::to_markdown(s.tree(), n, Form::Export).trim_end().to_owned() }
/// A line as it is, whatever its ids are: each step with its depth, its name, what it changes and until when.
fn shape(s: &Store, n: NodeId, names: bool) -> Vec<String> {
    let doc = s.tree();
    let Some(line) = line::line_of(doc, n) else { return vec![] };
    let all = line::steps_in(doc, line);
    let at = |r: &Slot| points(r).map_or("-".into(), |x| all.iter().position(|s| *s == x).map_or("gone".into(), |i| i.to_string()));
    all.iter().map(|&x| {
        let f = doc.get::<facet::Step>(x).unwrap();
        let changes: Vec<String> = doc.children(x).iter().filter_map(|c| doc.get::<facet::Change>(*c)).map(|c| format!("{:?}.{:?}={:?} {} {}", c.of.constant(), c.prop.constant(), c.value.constant(), at(&c.over), at(&c.until))).collect();
        format!("{}{} page {:?} focus {:?}: {changes:?}", ".".repeat(doc.depth(x)), if names { name_of(s, x) } else { String::new() }, f.page.constant(), f.focus.constant())
    }).collect()
}
/// Whether one who reads the text through meets the steps in the order of the line.
fn agree(s: &Store, n: NodeId) -> bool {
    let doc = s.tree();
    let all = line::steps_in(doc, line::line_of(doc, n).unwrap());
    let mut met = 0;
    for l in narrative::blocks(doc, n).into_iter().flat_map(|(_, c)| c.links()) {
        let i = all.iter().position(|s| s.to_string() == l).unwrap();
        // One that is behind was met before; those between say nothing here.
        let quiet = |s: &NodeId| !narrative::words(doc, n).contains_key(s);
        if i >= met && !all[met..i].iter().all(quiet) { return false }
        met = met.max(i + 1);
    }
    true
}

#[test]
fn an_edit_of_words_changes_links_and_nothing_else() {
    let mut seed = 5u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let text = "::view{show=p k0=3}\n\n:go[One.]{k1=5 as=one} And :go[two :go[in]{k0=4} it.]{k3=w5 until=last}\n\n:go[Three.]{k1=1}\n\n:go[Four.]{k0=9 as=last}";
    let (mut s, n) = scene(text);
    // A second text of the same line.
    write(&mut s, "<edit><narrative name=\"for beginners\"/></edit>").unwrap();
    let (m, line) = (named(&s, "for beginners"), line::line_of(s.tree(), n).unwrap());
    apply(&mut s, vec![Op::AddFacet { id: m, facet: facet::Narrative { line: to(Some(line)) }.wrap() }]).unwrap();
    let was = shape(&s, n, true);
    let steps = line::steps_in(s.tree(), line);
    write(&mut s, &format!("<edit><write narrative=\"{m}\">First :go[this]{{{}}}, then :go[that]{{last}}.</write></edit>", steps[1])).unwrap();
    assert_eq!(shape(&s, n, true), was, "a text that only links makes no step");
    for _ in 0..200 {
        let of = [n, m][r(2)];
        let all = narrative::blocks(s.tree(), of);
        let (b, mut c) = all[r(all.len())].clone();
        let edit = match r(6) {
            0 => Edit::Delete { id: b.to_string() },
            1 => Edit::Move { id: b.to_string(), after: (r(3) > 0).then(|| all[r(all.len())].0).filter(|a| *a != b).map(|a| a.to_string()) },
            // A copy, with its links.
            2 => Edit::Insert { key: "k".into(), after: Some(all[r(all.len())].0.to_string()), block: c },
            3 => { c.marks.clear(); Edit::Set { id: b.to_string(), block: c } }
            // Cut in the middle: two links to one step.
            4 => { let at = c.text.len() / 2; c.text.truncate(at); c.marks.iter_mut().for_each(|m| { m.end = m.end.min(at); m.start = m.start.min(at) }); c.marks.retain(|m| m.start < m.end); Edit::Set { id: b.to_string(), block: c } }
            _ => Edit::Insert { key: "k".into(), after: None, block: BlockContent::paragraph("New words.") },
        };
        let ops = narrative::plan(s.tree(), of, &[edit], &[], Default::default()).unwrap().ops;
        assert!(ops.iter().all(|op| match op { Op::Create { ty: t, .. } => *t == ty("block"), Op::Set { path, .. } => ["block", "richtext"].contains(&path.facet.name()), Op::Delete { id } | Op::Reorder { id, .. } => s.tree().live(*id).unwrap().ty == ty("block"), _ => false }), "{ops:?}");
        apply(&mut s, ops).unwrap();
        if narrative::blocks(s.tree(), of).is_empty() || r(3) == 0 { s.undo(0).unwrap().unwrap(); }
        assert_eq!(shape(&s, n, true), was);
    }
}

#[test]
fn a_new_step_goes_after_the_last_that_was_met() {
    let (mut s, n) = scene("::view{show=p}\n\n:go[One.]{k0=1 as=one}\n\n:go[Two :go[a]{k1=1 as=a} and :go[b]{k1=2 as=b}.]{k3=w1 as=two}\n\n:go[Three.]{k0=3 as=three}");
    let blocks: Vec<NodeId> = narrative::blocks(s.tree(), n).into_iter().map(|b| b.0).collect();
    let order = |s: &Store| { let doc = s.tree(); line::steps_in(doc, line::line_of(doc, n).unwrap()).into_iter().map(|x| format!("{}{}", ".".repeat(doc.depth(x) - 1), name_of(s, x))).collect::<Vec<_>>().join(" ") };
    assert_eq!(order(&s), " one two .a .b three");
    let id = |s: &Store, name: &str| line::steps_in(s.tree(), line::line_of(s.tree(), n).unwrap()).into_iter().find(|x| name_of(s, *x) == name).unwrap();
    let mut put = |s: &mut Store, after: NodeId, text: &str, should: &str| {
        write(s, &format!("<edit><write narrative=\"{n}\" after=\"{after}\">{text}</write></edit>")).unwrap();
        assert!(agree(s, n), "{}", told(s, n));
        assert_eq!(order(s), should);
        s.undo(0).unwrap().unwrap();
    };
    put(&mut s, blocks[0], ":go[x]{as=x}", " x one two .a .b three");
    put(&mut s, blocks[1], ":go[x]{as=x} :go[y :go[z]{as=z}]{as=y}", " one x y .z two .a .b three");
    put(&mut s, blocks[2], ":go[x]{as=x}", " one two .a .b x three");
    put(&mut s, blocks[3], ":go[x]{as=x}", " one two .a .b three x");
    // Without words, on a line of its own, and in the words.
    put(&mut s, blocks[1], "::step{as=x}", " one x two .a .b three");
    // Words that look back, and then something new: it is not put there.
    let one = id(&s, "one");
    put(&mut s, blocks[2], &format!("As :go[one]{{{one}}} did, :go[x]{{as=x}}"), " one two .a .b x three");
    // In the words of one that is there: before what is met later, after what was.
    let (two, a, b) = (id(&s, "two"), id(&s, "a"), id(&s, "b"));
    let mut again = |s: &mut Store, text: String, should: &str| {
        write(s, &format!("<edit><rewrite block=\"{}\">{text}</rewrite></edit>", blocks[2])).unwrap();
        assert!(agree(s, n));
        assert_eq!(order(s), should);
        s.undo(0).unwrap().unwrap();
    };
    again(&mut s, format!(":go[Two :go[x]{{as=x}} :go[a]{{{a}}} and :go[b]{{{b}}}.]{{{two}}}"), " one two .x .a .b three");
    again(&mut s, format!(":go[Two :go[a]{{{a}}} :step{{as=x}} and :go[b]{{{b}}}.]{{{two}}}"), " one two .a .x .b three");
    again(&mut s, format!(":go[Two :go[a]{{{a}}} and :go[b]{{{b}}} :go[x]{{as=x}}.]{{{two}}} :go[y]{{as=y}}"), " one two .a .b .x y three");
    // The one around them has no words here: out of it, once all that is in it is met, and else beside them.
    again(&mut s, format!(":go[a]{{{a}}} :go[x]{{as=x}} :go[b]{{{b}}} :go[y]{{as=y}}"), " one two .a .x .b y three");
}

/// A random line with a text that speaks of it in its order, some steps without words, some twice.
fn random_text(r: &mut dyn FnMut(usize) -> usize) -> String {
    let total = 3 + r(5);
    // It begins with a page; or with steps, whose page is turned to by one without words.
    let mut out = String::from(["::view{show=p k0=7}", "::step{show=p}", "::step{show=q}\n\nFirst.\n\n::step{show=p k0=7}"][r(3)]);
    let on = |r: &mut dyn FnMut(usize) -> usize, i: usize, q: bool| {
        let change = |r: &mut dyn FnMut(usize) -> usize| match r(6) { x if q => if x < 3 { "z=4".into() } else { "time=1".into() }, 0 => format!("k0={}", r(9)), 1 => format!("k1={}.5", r(9)), 2 => format!("k3=\"a w{}\"", r(9)), 3 => "r.fill=#ff0000".into(), 4 => format!("time={}", r(4)), _ => "time=fall".into() };
        let mut s = change(r);
        if i + 1 < total && r(3) == 0 { s += &format!(" over=s{}", i + 1 + r(total - i - 1)) }
        if i + 1 < total && r(3) == 0 { s += &format!("; {} until=s{}", change(r), i + 1 + r(total - i - 1)) }
        format!("{s} as=s{i}{}", if r(4) == 0 && !q { " focus=r" } else { "" })
    };
    let says = |r: &mut dyn FnMut(usize) -> usize, i: usize| on(r, i, false);
    let mut i = 0;
    while i < total {
        match r(5) {
            0 if i + 2 < total => {
                out += &format!("\n\n:go[Some :go[a]{{{}}} :step{{{}}} words.]{{{}}}", says(r, i + 1), says(r, i + 2), says(r, i));
                i += 3;
            }
            1 => { out += &format!("\n\n::step{{{}}}", says(r, i)); i += 1; }
            2 => { out += &format!("\n\n- A :go[thing]{{{}}}, *and* :go[again]{{s{i}}}", says(r, i)); i += 1; }
            3 => { out += &format!("\n\nPlain.\n\n::view[Look.]{{show=q {}}}", on(r, i, true)); out += "\n\n::view{show=p}"; i += 1; }
            _ => { out += &format!("\n\nThen :go[it **goes**]{{{}}} on.", says(r, i)); i += 1; }
        }
    }
    out
}

#[test]
fn a_text_that_is_read_out_and_written_again_changes_nothing_with_ids_and_makes_the_same_without() {
    let mut seed = 3u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let mut quiet = 0;
    for case in 0..150 {
        let text = random_text(&mut r);
        let (mut s, n) = scene(&text);
        assert!(agree(&s, n), "{text}");
        let (was, doc) = (shape(&s, n, true), line::steps_in(s.tree(), line::line_of(s.tree(), n).unwrap()));
        quiet += doc.iter().filter(|x| !narrative::words(s.tree(), n).contains_key(x)).count();
        // As a program is given it, and as who looks at the document is: no step is touched.
        for form in [Form::Edit, Form::View] {
            let md = narrative::to_markdown(s.tree(), n, form);
            write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap_or_else(|e| panic!("case {case}: {e}\n{md}"));
            let ops = &s.history().past().last().unwrap().ops;
            assert!(ops.iter().all(|op| match op { Op::Create { ty: t, .. } => *t == ty("block"), Op::Delete { id } => s.tree().node(*id).unwrap().ty == ty("block"), _ => false }), "case {case}: {ops:?}\n{md}");
            assert_eq!(narrative::to_markdown(s.tree(), n, Form::Edit), if form == Form::Edit { md } else { narrative::to_markdown(s.tree(), n, Form::Edit) });
        }
        // Without ids: another line, the same.
        let md = told(&s, n);
        write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\" line=\"new\"><![CDATA[{md}]]></write></edit>")).unwrap_or_else(|e| panic!("case {case}: {e}\n{md}"));
        let now = line::steps_in(s.tree(), line::line_of(s.tree(), n).unwrap());
        assert!(now.iter().all(|x| !doc.contains(x)) && doc.iter().all(|x| s.tree().is_live(*x)), "the old line is left");
        assert_eq!(shape(&s, n, true), was, "case {case}:\n{text}\n\n{md}");
        assert_eq!(told(&s, n), md);
    }
    assert!(quiet > 100, "{quiet}");
}

#[test]
fn what_a_text_no_longer_speaks_of_still_happens_and_the_reply_says_so() {
    let (mut s, n) = scene("::view{show=p}\n\n:go[One.]{k0=5}\n\n:go[Two.]{k1=6 k3=w2 as=two}");
    let (one, two) = (s.step(n, 0).unwrap().unwrap(), s.step(n, 1).unwrap().unwrap());
    let blocks: Vec<NodeId> = narrative::blocks(s.tree(), n).into_iter().map(|b| b.0).collect();
    let said = write(&mut s, &format!("<edit><rewrite block=\"{}\">Other words.</rewrite></edit>", blocks[1])).unwrap();
    assert!(said.iter().any(|l| l.contains(&format!("steps-without-words=\"{one}\""))), "{said:?}");
    s.go_to(n, 1, How::At(1.)).unwrap();
    let k = |s: &Store, k: &str| s.resolved(named(s, k), "let.value".parse().unwrap()).unwrap();
    assert_eq!((k(&s, "k0"), k(&s, "k1")), (Value::Number(5.), Value::Number(6.)));
    assert_eq!(told(&s, n), "::view{show=p}\n\n::step{k0=5}\n\nOther words.\n\n:go[Two.]{k1=6 k3=w2 as=two}");
    // A step that is written out says exactly this. A link alone leaves it as it is.
    write(&mut s, &format!("<edit><rewrite block=\"{}\">:go[Two]{{{two}}} and :go[again.]{{two}}</rewrite></edit>", blocks[2])).unwrap();
    assert_eq!((k(&s, "k1"), k(&s, "k3")), (Value::Number(6.), Value::Str("w2".into())));
    write(&mut s, &format!("<edit><rewrite block=\"{}\">:go[Two.]{{{two} k1=8}}</rewrite></edit>", blocks[2])).unwrap();
    assert_eq!((k(&s, "k1"), k(&s, "k3"), name_of(&s, two)), (Value::Number(8.), Value::Str("w0".into()), String::new()));
    // To take one away is an act of its own. Then its link is words.
    write(&mut s, &format!("<edit><delete id=\"{two}\"/></edit>")).unwrap();
    assert_eq!(k(&s, "k1"), Value::Number(2.));
    assert!(told(&s, n).ends_with("\n\nTwo."));
    s.undo(0).unwrap().unwrap();
    assert!(told(&s, n).ends_with(":go[Two.]{k1=8}"));
    for (text, why) in [
        (format!(":go[x]{{{n}}}"), "is no step of this text's line"),
        (":go[x]{nobody}".into(), "no step has that name"),
        (format!(":go[x]{{{one} k0=1}} :go[y]{{{one} k0=2}}"), "written out twice"),
        (":go[x]{k0=1 over=later}".into(), "no step has that name"),
    ] {
        let e = write(&mut s, &format!("<edit><write narrative=\"{n}\">{text}</write></edit>")).expect_err(&text);
        assert!(e.contains(why), "{text}: {e}");
    }
}

#[test]
fn what_names_a_value_follows_it_and_what_can_not_be_is_told() {
    let mut s = Store::new();
    write(&mut s, r##"<edit><composition id="$c" name="p" dims="2d"><let name="heat" value="300" names='{"melting": 1687}'/><let name="on" value="false"/></composition>
        <narrative id="$n" name="a story"/><write narrative="$n">::view{show=p}

:go[Hot.]{heat=melting on=true}</write></edit>"##).unwrap();
    let n = named(&s, "a story");
    s.go_to(n, 0, How::At(1.)).unwrap();
    let heat = named(&s, "heat");
    let seen = |s: &Store| s.resolved(heat, "let.value".parse().unwrap()).unwrap();
    assert_eq!(seen(&s), Value::Number(1687.));
    write(&mut s, &format!(r#"<edit><set id="{heat}" names='{{"melting": 1500}}'/></edit>"#)).unwrap();
    assert_eq!(seen(&s), Value::Number(1500.), "the name means another number now");
    // What it is of cannot have it any more; the other change goes on.
    write(&mut s, &format!(r#"<edit><set id="{heat}" names=""/></edit>"#)).unwrap();
    assert_eq!(seen(&s), Value::Number(300.));
    let story = line::story(s.tree(), n);
    assert_eq!((story.changes.len(), story.steps[1].errors.len()), (1, 1), "{:?}", story.steps[1].errors);
    // And it can be written back as it is.
    let md = narrative::to_markdown(s.tree(), n, Form::Edit);
    write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap();
    assert_eq!(line::story(s.tree(), n).steps[1].errors.len(), 1);
}

/// Found in the first review of this (2026-12-31), each by itself.
#[test]
fn what_the_first_review_found() {
    let k = |s: &Store, k: &str| s.resolved(named(s, k), "let.value".parse().unwrap()).unwrap();
    let names = |s: &Store, n| line::steps_in(s.tree(), line::line_of(s.tree(), n).unwrap()).into_iter().map(|x| name_of(s, x)).collect::<Vec<_>>();
    // A step made in the editor between the words of two others in one paragraph; one without words before all.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=1 as=a} and :go[B]{k0=2 as=b}");
    let (b, mut c) = narrative::blocks(s.tree(), n)[1].clone();
    c.marks.push(narrative::Mark { kind: "go".into(), start: 2, end: 5, target: Some("~1".into()), ..Default::default() });
    let said = [line::Said { key: "~1".into(), name: Some("x".into()), ..Default::default() }];
    let ops = narrative::plan(s.tree(), n, &[Edit::Set { id: b.to_string(), block: c }], &said, Default::default()).unwrap().ops;
    apply(&mut s, ops).unwrap();
    write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"\">::step{{as=y}}</write></edit>")).unwrap();
    assert_eq!(names(&s, n), ["y", "", "a", "x", "b"]);
    // On a new line there is no step of the old one; and words alone leave it.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=1 as=a}");
    let (a, was) = (s.step(n, 0).unwrap().unwrap(), line::line_of(s.tree(), n));
    let e = write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\" line=\"new\">::view{{show=p}}\n\n:go[A]{{{a} k0=9}}</write></edit>")).unwrap_err();
    assert!(e.contains("no step of this text's line"), "{e}");
    write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\" line=\"new\">Words.</write></edit>")).unwrap();
    assert!(was.is_some() && line::line_of(s.tree(), n).is_none());
    // Two changes of one thing with other ends keep their order.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=1 until=b; k0=2 as=a} :go[B]{as=b}");
    let (mut t, m) = scene(&told(&s, n));
    for (s, n) in [(&mut s, n), (&mut t, m)] { s.go_to(n, 0, How::At(1.)).unwrap(); }
    assert_eq!((k(&s, "k0"), k(&t, "k0")), (Value::Number(2.), Value::Number(2.)));
    // The line goes and comes back.
    let line = line::line_of(s.tree(), n).unwrap();
    write(&mut s, &format!("<edit><delete id=\"{line}\"/></edit>")).unwrap();
    assert_eq!(k(&s, "k0"), Value::Number(1.));
    s.undo(0).unwrap().unwrap();
    assert_eq!(k(&s, "k0"), Value::Number(2.));
    // What was tried goes back to what lies beneath, and not by way of what the step had said.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=10 until=b} :go[B]{as=b}");
    s.go_to(n, 0, How::At(1.)).unwrap();
    let leaf = Leaf { node: named(&s, "k0"), path: "let.value".parse().unwrap() };
    assert!(s.try_values(vec![(leaf, Value::Number(1.))]));
    s.go_to(n, 1, How::At(0.5)).unwrap();
    assert_eq!(k(&s, "k0"), Value::Number(1.));
    // No words of a step at all: the steps stand in front.
    let (s, n) = scene("::step{as=a}\n\nWords.");
    let q = line::quiet(s.tree(), line::line_of(s.tree(), n).unwrap(), &narrative::blocks(s.tree(), n).into_iter().map(|b| b.1).collect::<Vec<_>>());
    assert_eq!((q[0].block, q[0].at, q[0].after), (0, 0, false));
    // What it brings into sight is gone, and its page: it can still be written back.
    let (mut s, n) = scene("::view{show=q}\n\n:go[A]{z=1 focus=z}");
    let (q, z) = (named(&s, "q"), named(&s, "z"));
    write(&mut s, &format!("<edit><delete id=\"{q}\"/></edit>")).unwrap();
    assert!(!s.tree().is_live(z));
    let was = shape(&s, n, true);
    let md = narrative::to_markdown(s.tree(), n, Form::Edit);
    write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap_or_else(|e| panic!("{e}\n{md}"));
    assert_eq!(shape(&s, n, true), was);
    // Names that mean something else by now.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k1=5}");
    let md = narrative::to_markdown(s.tree(), n, Form::Edit);
    let (one, two) = (named(&s, "k0"), named(&s, "k1"));
    write(&mut s, &format!("<edit><set id=\"{two}\" name=\"old\"/><set id=\"{one}\" name=\"k1\"/></edit>")).unwrap();
    let narrate = |s: &Store, md: &str| iron_document::edit::plan_intents(s, &serde_json::json!([{ "op": "narrate", "narrative": n.to_string(), "text": md, "was": md }])).map(drop).map_err(|e| e.message());
    assert!(narrate(&s, &md).unwrap_err().contains("read it again"));
    assert!(narrate(&s, &narrative::to_markdown(s.tree(), n, Form::Edit)).is_ok());
}

#[test]
fn what_the_other_first_review_found() {
    let k = |s: &Store, k: &str| s.resolved(named(s, k), "let.value".parse().unwrap()).unwrap();
    let pages = |s: &Store, n| line::story(s.tree(), n).steps.iter().map(|x| x.page.map_or("none".into(), |p| name_of(s, p))).collect::<Vec<_>>().join(" ");
    let base = "::view{show=p}\n\n:go[One.]{k0=5}\n\n:go[Two.]{k1=6}\n\n:go[Three.]{k0=9}";
    let put = |s: &mut Store, n: NodeId, after: &str, text: &str| write(s, &format!("<edit><write narrative=\"{n}\" after=\"{after}\">{text}</write></edit>"));
    // A step keeps its page, whatever else is written of it; and a view says which.
    let (mut s, n) = scene(base);
    let block = |s: &Store, i: usize| narrative::blocks(s.tree(), n)[i].clone();
    let first = block(&s, 0);
    write(&mut s, &format!("<edit><rewrite block=\"{}\">::view{{{} k2=4}}</rewrite></edit>", first.0, first.1.step)).unwrap();
    assert_eq!(pages(&s, n), "p p p p");
    assert!(put(&mut s, n, "end", "::view[Look.]{k0=1}").unwrap_err().contains("says which page"));
    // A second text speaks of the steps by their ids, or by the names on the page that the line has there, and has their line by that alone.
    let one = s.step(n, 0).unwrap().unwrap();
    put(&mut s, n, "end", "::view{show=q}\n\n:go[Four.]{z=3 as=four}").unwrap();
    write(&mut s, &format!("<edit><narrative id=\"$m\" name=\"short\"/><write narrative=\"$m\">First :go[this]{{{one}}}, :go[more]{{k3=w8}}, :e[a thing]{{k1}}, :go[then]{{four}} :go[that.]{{z=9}}</write></edit>")).unwrap();
    let m = named(&s, "short");
    assert_eq!((line::line_of(s.tree(), m), pages(&s, m).as_str()), (line::line_of(s.tree(), n), "p p p p p q q q"));
    let md = narrative::to_markdown(s.tree(), m, Form::Edit);
    assert!(md.contains(" k3=w8}:step{") && md.contains(" show=q}, :e[a thing]{k1}, "), "{md}");
    write(&mut s, &format!("<edit><write narrative=\"{m}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap();
    assert_eq!(narrative::to_markdown(s.tree(), m, Form::Edit), md);
    // Another page in the middle of it: what follows there is on that, up to the next that turns it.
    let two = block(&s, 1).0;
    put(&mut s, n, &two.to_string(), "::view{show=q}\n\n:go[Here]{z=7}").unwrap();
    // Links brought from another line are words; in a text that has none, they bring theirs.
    write(&mut s, "<edit><narrative id=\"$o\" name=\"other\"/><write narrative=\"$o\">::view{show=p}\n\n:go[Else]{k1=1}</write><narrative name=\"empty\"/></edit>").unwrap();
    for (name, keeps) in [("other", false), ("empty", true)] {
        let o = named(&s, name);
        let ops = narrative::plan(s.tree(), o, &[Edit::Insert { key: "k".into(), after: None, block: block(&s, 1).1 }], &[], Default::default()).unwrap().ops;
        apply(&mut s, ops).unwrap();
        assert_eq!((narrative::blocks(s.tree(), o)[0].1.links().is_empty(), line::line_of(s.tree(), o) == line::line_of(s.tree(), n)), (!keeps, keeps));
    }
    // Without the block that turns the page, a text is written out with what does so first: no id of this document is in it.
    let (mut s, n) = scene(base);
    let b = narrative::blocks(s.tree(), n)[0].0;
    write(&mut s, &format!("<edit><delete id=\"{b}\"/></edit>")).unwrap();
    assert_eq!(told(&s, n), "::step{show=p}\n\n:go[One.]{k0=5}\n\n:go[Two.]{k1=6}\n\n:go[Three.]{k0=9}");
    // Before what is met later, also where that is in the step just met.
    let (mut s, n) = scene("::view{show=p}\n\n:go[Two :go[a]{k0=1 as=a} :go[b]{k0=2 as=b}]{k1=9 as=two}");
    let b = narrative::blocks(s.tree(), n)[1].0;
    write(&mut s, &format!("<edit><rewrite block=\"{b}\">:go[Two]{{two}} :go[x]{{as=x}} :go[a]{{a}} :go[b]{{b}}</rewrite></edit>")).unwrap();
    assert_eq!(line::steps_in(s.tree(), line::line_of(s.tree(), n).unwrap()).into_iter().map(|x| name_of(&s, x)).collect::<Vec<_>>(), ["", "two", "x", "a", "b"]);
    // Who has read a step to its end stays there when it is split.
    let (mut s, n) = scene(base);
    s.go_to(n, 1, How::At(1.)).unwrap();
    let two = s.step(n, 1).unwrap().unwrap();
    let b = narrative::blocks(s.tree(), n)[2].0;
    write(&mut s, &format!("<edit><rewrite block=\"{b}\">:go[Two :go[a]{{k2=1}} :go[b]{{k2=2}}]{{{two}}}</rewrite></edit>")).unwrap();
    assert_eq!((k(&s, "k1"), k(&s, "k2")), (Value::Number(6.), Value::Number(2.)));
    // Words behind a step or a page on its line; one thing set twice, of which the last lies above; a link before what it is to.
    let (mut s, n) = scene("::view{show=p} Words.\n\n::step{k0=3 k0=4} and more");
    assert_eq!((told(&s, n).as_str(), line::story(s.tree(), n).changes.len()), ("::view{show=p}\n\n::step{k0=3 k0=4}\n\nWords.\n\nand more", 2));
    let e = put(&mut s, n, "end", ":go[x]{later} :go[y]{k0=1 as=later}").unwrap_err();
    assert!(e.contains("later is spoken of before it is written"), "{e}");
}

#[test]
fn what_the_second_review_found() {
    let k = |s: &Store, k: &str| s.resolved(named(s, k), "let.value".parse().unwrap()).unwrap();
    // What is written of a step has the order it is written in.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=2} :go[B]{as=b}");
    let (a, b) = (s.step(n, 0).unwrap().unwrap(), narrative::blocks(s.tree(), n)[1].0);
    for (sets, should) in [("k0=9 until=b; k0=2", 2.), ("k0=2; k0=9 until=b", 9.), ("k1=1; k0=9 until=b; k0=2", 2.), ("k0=2; k0=7", 7.), ("k0=3 until=b; k0=7; k1=5", 7.)] {
        write(&mut s, &format!("<edit><rewrite block=\"{b}\">:go[A]{{{a} {sets}}} :go[B]{{b}}</rewrite></edit>")).unwrap();
        s.go_to(n, 0, How::At(1.)).unwrap();
        assert_eq!(k(&s, "k0"), Value::Number(should), "{sets}: {}", told(&s, n));
        s.stop_reading();
    }
    // Before the first page there is none, and nothing on it to name.
    let e = write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"\">:go[Intro]{{k1=9}}</write></edit>")).unwrap_err();
    assert!(e.contains("nothing is called \"k1\""), "{e}");
    // On another line, the steps of the old one do not happen here. What is gone is not written for elsewhere; and a name may have any sign in it.
    let (mut t, m) = scene("::view{show=p}\n\n:go[A]{k0=2 k1=3 until=b} :go[B]{as=b} :go[C]{k2=1 as=\"c=d; e\"} :go[c]{\"c=d; e\"}");
    let (b, k1) = (named(&t, "b"), named(&t, "k1"));
    write(&mut t, &format!("<edit><delete id=\"{b}\"/><delete id=\"{k1}\"/></edit>")).unwrap();
    assert_eq!(told(&t, m), "::view{show=p}\n\n:go[A]{} B :go[C]{k2=1 as=\"c=d; e\"} :go[c]{\"c=d; e\"}");
    assert_eq!(told(&t, m), { let (u, o) = scene(&told(&t, m)); told(&u, o) });
    let said = write(&mut t, &format!("<edit><write narrative=\"{m}\" after=\"all\" line=\"new\">Words.</write></edit>")).unwrap();
    assert!(!said.iter().any(|l| l.contains("steps-without-words")), "{said:?}");
    // What is imported makes steps of its own, whatever ids are in it.
    let was = shape(&s, n, true);
    let text = narrative::parse_markdown(&format!("::view{{show=p}}\n\n:go[A]{{{a} k0=8}} and :go[hot]{{{a} bad=7}}, :go[again]{{{a}}}"));
    let (id, ops, wrong) = narrative::create_ops(s.tree(), "import", text).unwrap();
    apply(&mut s, ops).unwrap();
    assert_eq!((shape(&s, n, true), wrong.len()), (was, 2), "{wrong:?}");
    assert_eq!(told(&s, id), "::view{show=p}\n\n:go[A]{k0=8} and :go[hot]{}, again");
    // A page that another text took away: here its block is words, and can be written back.
    let (view, first) = narrative::blocks(s.tree(), n).into_iter().map(|(b, c)| (b, c.step)).next().unwrap();
    write(&mut s, &format!("<edit><rewrite block=\"{}\">::view[Look here.]{{{first}}}</rewrite></edit>", view)).unwrap();
    let ops = narrative::plan(s.tree(), n, &[Edit::Delete { id: first }], &[], Default::default()).unwrap().ops;
    apply(&mut s, ops).unwrap();
    let md = narrative::to_markdown(s.tree(), n, Form::Edit);
    assert!(md.starts_with("Look here.\n"), "{md}");
    write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap();
}

/// A name in a step, and one in the words around it, are of the page that the line shows there, wherever they are written: `both` is on each page.
#[test]
fn a_name_is_of_the_page_that_is_shown_where_it_stands() {
    let mut seed = 21u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let (mut put, mut refused, mut other) = (0, 0, 0);
    for case in 0..60 {
        let text = random_text(&mut r);
        let (mut s, n) = scene(&text);
        let pages = [named(&s, "p"), named(&s, "q")];
        write(&mut s, &format!("<edit>{}</edit>", pages.map(|p| format!("<let in=\"{p}\" name=\"both\" value=\"1\"/>")).concat())).unwrap();
        for _ in 0..6 {
            // Some of the pages are turned to by steps whose words are gone.
            let blocks = narrative::blocks(s.tree(), n);
            if r(3) == 0 && blocks.len() > 2 {
                let b = blocks[r(blocks.len())].0;
                write(&mut s, &format!("<edit><delete id=\"{b}\"/></edit>")).unwrap();
            }
            let blocks = narrative::blocks(s.tree(), n);
            let after = match r(blocks.len() + 1) { 0 => String::new(), i => blocks[i - 1].0.to_string() };
            let look = ["", "::view{show=q}\n\n", "::step{show=p}\n\n"][[0, 0, 0, 1, 2][r(5)]];
            let was: Vec<NodeId> = line::line_of(s.tree(), n).map(|l| line::steps_in(s.tree(), l)).unwrap();
            if write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"{after}\">{look}:e[one]{{both}} and :go[x]{{both=5}} :e[it]{{both}}</write></edit>")).is_err() { refused += 1; continue }
            let story = line::story(s.tree(), n);
            let new = story.steps.iter().find(|x| !was.contains(&x.id) && !x.cut).unwrap();
            let of = points(&s.tree().children(new.id).iter().find_map(|c| s.tree().get::<facet::Change>(*c)).unwrap().of).unwrap();
            assert_eq!(s.tree().parent_of(of), new.page, "case {case}: {after:?}\n{}", narrative::to_markdown(s.tree(), n, Form::View));
            let words = narrative::blocks(s.tree(), n).into_iter().map(|b| b.1).find(|c| c.links().contains(&new.id.to_string())).unwrap();
            assert_eq!(words.marks.iter().filter(|m| m.kind == "mention").next_back().unwrap().target, Some(of.to_string()));
            // And who reads it out and writes it again finds the same.
            for form in [Form::Edit, Form::View] {
                let (md, before) = (narrative::to_markdown(s.tree(), n, form), shape(&s, n, true));
                write(&mut s, &format!("<edit><write narrative=\"{n}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap_or_else(|e| panic!("case {case}: {e}\n{md}"));
                assert_eq!(shape(&s, n, true), before, "case {case}\n{md}");
            }
            put += 1;
            other += (new.page == Some(pages[1])) as usize;
        }
    }
    assert!(put > 200 && refused < 100 && other > 20, "{put} {refused} {other}");
}

#[test]
fn what_the_third_review_found() {
    let k = |s: &Store, k: &str| s.resolved(named(s, k), "let.value".parse().unwrap()).unwrap();
    let back = |s: &mut Store, n: NodeId| { let md = narrative::to_markdown(s.tree(), n, Form::Edit); write(s, &format!("<edit><write narrative=\"{n}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap_or_else(|e| panic!("{e}\n{md}")); };
    // Two layers of one thing that have come to end together: both stay.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=9 over=b; k0=5} :go[B]{as=b}");
    let first = line::story(s.tree(), n).changes[0].id;
    apply(&mut s, vec![Op::Set { id: first, path: "change.over".parse().unwrap(), slot: to(None) }]).unwrap();
    let was = shape(&s, n, true);
    s.go_to(n, 0, How::At(0.5)).unwrap();
    let half = k(&s, "k0");
    back(&mut s, n);
    assert_eq!((shape(&s, n, true), k(&s, "k0")), (was, half));
    // No text deletes a step that another has words for, whatever its panel knows.
    let a = s.step(n, 0).unwrap().unwrap();
    write(&mut s, &format!("<edit><narrative id=\"$m\" name=\"short\"/><write narrative=\"$m\">Only :go[this.]{{{a}}}</write></edit>")).unwrap();
    let e = narrative::plan(s.tree(), n, &[Edit::Delete { id: a.to_string() }], &[], Default::default()).unwrap_err();
    assert!(e.contains("short has words for it"), "{e}");
    // The line is gone, and words are typed: when it comes back, the text has it.
    let line = line::line_of(s.tree(), n).unwrap();
    apply(&mut s, vec![Op::Delete { id: line }]).unwrap();
    let ops = narrative::plan(s.tree(), n, &[Edit::Insert { key: "k".into(), after: None, block: BlockContent::paragraph("More.") }], &[], Default::default()).unwrap().ops;
    assert_eq!(ops.len(), 1, "{ops:?}");
    // What is gone is not written for elsewhere: a clip, a page, what is looked at.
    let (mut s, n) = scene("::view{show=q}\n\n::view{show=p}\n\n:go[A]{time=fall k0=2 focus=\"k1 k2\" as=a} :go[a]{a}");
    let gone = ["fall", "q", "k1"].map(|x| format!("<delete id=\"{}\"/>", named(&s, x))).concat();
    write(&mut s, &format!("<edit>{gone}</edit>")).unwrap();
    assert_eq!(told(&s, n), "::view{}\n\n::view{show=p}\n\n:go[A]{k0=2 as=a focus=k2} :go[a]{a}");
    back(&mut s, n);
    // An id is nothing in another document, whatever it is of there: what is exported by one is left out, and told; and so is all else that has one.
    let (s, n) = scene("::view{show=p}\n\n:go[A]{k0=2 as=a} :go[B]{as=b}");
    let b = narrative::blocks(s.tree(), n)[0].1.step.clone();
    let (mut t, _) = scene("::view{show=p}\n\n:go[X]{k0=3}");
    let k1 = named(&t, "k1");
    let nodes = t.tree().live_nodes().count();
    let text = format!("::view{{show=p}}\n\n:go[A]{{{k1}=5 k0=7 focus=\"{k1} k2\"}} :go[B]{{k0=1 until={b}; time={b}; as=b}} :e[it]{{{k1}}} :val{{{k1}}} :go[C]{{r.fill=#ff0000}}\n\n::view{{show={b}}}");
    let (m, ops, wrong) = narrative::create_ops(t.tree(), "import", narrative::parse_markdown(&text)).unwrap();
    let new: Vec<NodeId> = ops.iter().filter_map(|o| match o { Op::Create { id, .. } => Some(*id), _ => None }).collect();
    assert!(ops.iter().all(|o| match o { Op::Create { .. } => true, Op::AddFacet { id, .. } | Op::Set { id, .. } => new.contains(id), _ => false }));
    apply(&mut t, ops).unwrap();
    assert!(t.tree().live_nodes().count() > nodes && wrong.len() >= 7, "{wrong:?}");
    let out = told(&t, m);
    assert!(out.starts_with("::view{show=p}\n\n:go[A]{k0=7 focus=k2} :go[B]{as=b} it "), "{out}");
    assert!(out.contains(" :go[C]{r.fill=#ff0000}") && !out.contains(&k1.to_string()), "{out}");
    // Words that name what is gone are written back as they are; what never was is a slip.
    let (mut s, n) = scene("::view{show=p}\n\n:e[k]{k1} is :val{k1}.");
    let k1 = named(&s, "k1");
    write(&mut s, &format!("<edit><delete id=\"{k1}\"/></edit>")).unwrap();
    back(&mut s, n);
    assert!(write(&mut s, &format!("<edit><write narrative=\"{n}\">:e[x]{{#zz}}</write></edit>")).unwrap_err().contains("gone, or no id"));
    // A name with a sign that means something here; and two steps with one name.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k1=4}");
    let k1 = named(&s, "k1");
    write(&mut s, &format!("<edit><set id=\"{k1}\" name=\"E=m\"/></edit>")).unwrap();
    back(&mut s, n);
    let e = write(&mut s, &format!("<edit><write narrative=\"{n}\">:go[x]{{k0=1 until=b}} :go[y]{{as=b}} :go[z]{{as=b}}</write></edit>")).unwrap_err();
    assert!(e.contains("several steps have that name"), "{e}");
    // The same view twice is no fault, by its name.
    let (s, n) = scene("::view{show=p as=here}\n\nWords.\n\n::view[Again.]{here}");
    assert_eq!(told(&s, n), "::view{show=p as=here}\n\nWords.\n\n::view[Again.]{here}");
}

#[test]
fn what_the_fourth_review_found() {
    // Of two layers of one thing that end together one is another now: both are there, here and in another document.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A]{k0=9 k0=5}");
    let (a, b) = (s.step(n, 0).unwrap().unwrap(), narrative::blocks(s.tree(), n)[1].0);
    let ids = |s: &Store| line::story(s.tree(), n).changes.iter().map(|c| c.id).collect::<Vec<_>>();
    let was = ids(&s);
    write(&mut s, &format!("<edit><rewrite block=\"{b}\">:go[A]{{{a} k0=8 k0=5}}</rewrite></edit>")).unwrap();
    assert_eq!((told(&s, n).as_str(), ids(&s)), ("::view{show=p}\n\n:go[A]{k0=8 k0=5}", was));
    assert_eq!({ let (t, m) = scene(&told(&s, n)); told(&t, m) }, told(&s, n));
    // One before all words stands at the beginning of their line, also when something is written before them.
    let (s, n) = scene("::step{as=a}\n\nx:go[Go]{as=b}");
    let q = line::quiet(s.tree(), line::line_of(s.tree(), n).unwrap(), &narrative::blocks(s.tree(), n).into_iter().map(|b| b.1).collect::<Vec<_>>());
    assert_eq!((q[0].block, q[0].at, told(&s, n).as_str()), (0, 0, "::step{as=a}\n\nx:go[Go]{as=b}"));
    // A view whose page is not here is words, and what else it did a step without any.
    let (mut s, _) = scene("Words.");
    let (m, ops, wrong) = narrative::create_ops(s.tree(), "import", narrative::parse_markdown("::view[Look]{}\n\n::view[There]{show=nowhere k0=3}\n\n::view{show=p k0=4}\n\n::view[Far]{show=nowhere as=here}\n\n::view[Again]{here}")).unwrap();
    apply(&mut s, ops).unwrap();
    assert_eq!(wrong.len(), 6, "{wrong:?}");
    let md = narrative::to_markdown(s.tree(), m, Form::Edit);
    assert!(md.starts_with("Look\n\n") && !md.contains("::view["), "{md}");
    write(&mut s, &format!("<edit><write narrative=\"{m}\" after=\"all\"><![CDATA[{md}]]></write></edit>")).unwrap();
    assert_eq!(narrative::to_markdown(s.tree(), m, Form::Edit), md);
    // A name that nothing has is no id either, and what cannot be had is words.
    let (id, ops, wrong) = narrative::create_ops(s.tree(), "names", narrative::parse_markdown("::view{show=p}\n\n:e[k]{a} :val{#4.x} :val{b} :go[x]{k0=1 until=c}")).unwrap();
    apply(&mut s, ops).unwrap();
    assert_eq!((wrong.len(), told(&s, id).as_str()), (4, "::view{show=p}\n\nk … … :go[x]{k0=1}"), "{wrong:?}");
    // A step in which another has words for one stays too.
    let (mut s, n) = scene("::view{show=p}\n\n:go[A :go[b]{k0=1 as=b}]{as=a}");
    let (a, b) = (named(&s, "a"), named(&s, "b"));
    write(&mut s, &format!("<edit><narrative id=\"$m\" name=\"short\"/><write narrative=\"$m\">Only :go[this.]{{{b}}}</write></edit>")).unwrap();
    assert!(narrative::plan(s.tree(), n, &[Edit::Delete { id: a.to_string() }], &[], Default::default()).unwrap_err().contains("short has words"));
}
