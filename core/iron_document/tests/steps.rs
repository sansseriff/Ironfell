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

struct Leaf2 { id: NodeId, cut: bool }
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
    let row: Vec<Leaf2> = leaves(s, line).into_iter().map(|id| Leaf2 { id, cut: points(&doc.get::<facet::Step>(id).unwrap().page).is_some() }).collect();
    let span = |step: NodeId| -> Option<(usize, usize)> {
        if !doc.is_live(step) || doc.top_root(step) != Some(line) || step == line { return None }
        let at: Vec<usize> = leaves(s, step).iter().map(|l| row.iter().position(|r| r.id == *l).unwrap()).collect();
        Some((at[0], *at.last().unwrap()))
    };
    let (mut layers, mut broken) = (vec![], 0);
    for n in doc.descendants(line) {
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

#[test]
fn a_line_comes_to_what_a_second_reader_makes_of_it() {
    let mut seed = 11u64;
    let mut r = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
    let (mut left_out, mut nested, mut looked) = (0, 0, 0);
    for case in 0..50 {
        let (mut s, text) = scene("Words.");
        let ids = LEAVES.map(|(n, _)| named(&s, n));
        let page = named(&s, "p");
        // The line of the text, and another, with a step of its own.
        let [line, other, foreign] = s.tree().next_ids(3).try_into().unwrap();
        let step = |id, parent, order, page: Option<NodeId>| Op::Create { id, ty: ty("step"), parent: Some(parent), order, facets: vec![{ let mut f = facet::Step::default(); f.page = to(page); f.wrap() }] };
        let root = |id, k| Op::Create { id, ty: ty("line"), parent: None, order: (0..k).fold(OrderKey::after(&s.tree().live(s.tree().last_root().unwrap()).unwrap().order), |o, _| OrderKey::after(&o)), facets: vec![] };
        let ops = vec![root(line, 0), root(other, 1), step(foreign, other, OrderKey::first(), None), Op::AddFacet { id: text, facet: facet::Narrative { line: to(Some(line)) }.wrap() }];
        apply(&mut s, ops).unwrap();
        s.set_playhead(page, r(5) as f64);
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
                    let cut = (r(4) == 0).then_some(page);
                    vec![step(doc.next_id(), parent, place(&mut r, parent), cut)]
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
            assert_eq!(story.steps.iter().map(|s| (s.id, s.cut)).collect::<Vec<_>>(), row.iter().map(|l| (l.id, l.cut)).collect::<Vec<_>>());
            assert_eq!((story.changes.len(), story.steps.iter().map(|s| s.errors.len()).sum::<usize>()), (layers.len(), broken), "each that can do nothing is told, and no other");
            s.stop_reading();
            let under = [0, 1, 2, 3, 4].map(|k| s.resolved(ids[k], LEAVES[k].1.parse().unwrap()).unwrap());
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
        }
    }
    assert!(left_out > 100 && nested > 50 && looked > 3000, "{left_out} {nested} {looked}");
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
    let mut out = String::from("::view{show=p k0=7}");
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
