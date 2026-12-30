//! plans/specs/narrative-panel.md phase 1: narratives as nodes. Block edits
//! become one transaction that undo reverses; content survives save and
//! load; the span index finds mentions and marks them stale when their
//! target goes; the model's view reads the narrative as markdown.

use iron_document::narrative::{self, BlockContent, Edit};
use iron_document::*;

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn texts(store: &Store, n: NodeId) -> Vec<String> {
    narrative::blocks(store.tree(), n).into_iter().map(|(_, c)| c.text).collect()
}

/// A rect to mention, and a narrative of three blocks about it.
fn scene() -> (Store, NodeId, NodeId) {
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let rect = store.authored().next_id();
    let mut t = facet::Transform2d::default();
    t.x = Slot::Const(Value::Number(10.0));
    let mut s = facet::Size::default();
    s.w = Slot::Const(Value::Number(40.0));
    store
        .apply(tx("add rect", vec![Op::Create { id: rect, ty: TypeId::lookup("rect").unwrap(), parent: Some(page), order: OrderKey::first(), facets: vec![t.wrap(), s.wrap()] }]))
        .unwrap();
    let blocks = narrative::parse_markdown(&format!("# A lesson\n\nThe :e[box]{{{rect}}} is :val{{{rect}.size.w digits=0}} wide.\n\n- a point"));
    let (n, ops) = narrative::create_ops(store.tree(), "lesson", &blocks);
    store.apply(tx("add narrative", ops)).unwrap();
    (store, n, rect)
}

#[test]
fn a_narrative_is_blocks_in_order() {
    let (store, n, rect) = scene();
    let doc = store.tree();
    assert_eq!(narrative::narratives(doc), vec![n]);
    assert_eq!(narrative::find(doc, "lesson"), Some(n));
    assert_eq!(narrative::find(doc, &n.to_string()), Some(n));
    let b = narrative::blocks(doc, n);
    assert_eq!(b.iter().map(|(_, c)| c.kind.as_str()).collect::<Vec<_>>(), ["heading", "paragraph", "bullet"]);
    assert_eq!(b[1].1.marks[0].target.as_deref(), Some(rect.to_string().as_str()));
}

#[test]
fn edits_are_one_transaction_and_undo_reverses_them() {
    let (mut store, n, _) = scene();
    let ids: Vec<String> = narrative::blocks(store.tree(), n).into_iter().map(|(id, _)| id.to_string()).collect();
    let edits = vec![
        Edit::Insert { key: "k1".into(), after: Some(ids[0].clone()), block: BlockContent::paragraph("Inserted after the heading.") },
        Edit::Insert { key: "k2".into(), after: Some("k1".into()), block: BlockContent::paragraph("And after that.") },
        Edit::Set { id: ids[2].clone(), block: BlockContent { kind: "bullet".into(), text: "a changed point".into(), ..Default::default() } },
        Edit::Move { id: ids[0].clone(), after: Some(ids[2].clone()) },
        Edit::Delete { id: ids[1].clone() },
    ];
    let before = texts(&store, n);
    let planned = narrative::plan(store.tree(), n, &edits).unwrap();
    assert_eq!(planned.minted.len(), 2);
    store.apply(tx("edit narrative", planned.ops)).unwrap();
    assert_eq!(texts(&store, n), ["Inserted after the heading.", "And after that.", "a changed point", "A lesson"]);
    store.undo(0).unwrap().unwrap();
    assert_eq!(texts(&store, n), before, "one undo reverses every edit");
    store.redo(0).unwrap().unwrap();
    assert_eq!(texts(&store, n).len(), 4);

    // Content survives the canonical file.
    let loaded = Store::load(&store.save()).unwrap();
    assert_eq!(texts(&loaded, n), texts(&store, n));
    assert_eq!(narrative::blocks(loaded.tree(), n), narrative::blocks(store.tree(), n));
}

#[test]
fn bad_edits_are_refused_with_a_reason() {
    let (store, n, rect) = scene();
    let doc = store.tree();
    let err = |e: Edit| narrative::plan(doc, n, &[e]).unwrap_err();
    assert!(err(Edit::Delete { id: rect.to_string() }).contains("not a block"));
    assert!(err(Edit::Insert { key: "k".into(), after: None, block: BlockContent { kind: "table".into(), ..Default::default() } }).contains("unknown block kind"));
    let mut b = BlockContent::paragraph("ab");
    b.marks.push(narrative::Mark { kind: "strong".into(), start: 1, end: 9, ..Default::default() });
    assert!(err(Edit::Insert { key: "k".into(), after: None, block: b }).contains("outside the text"));
    assert!(narrative::plan(doc, rect, &[]).unwrap_err().contains("not a live narrative"));
}

#[test]
fn the_span_index_finds_mentions_and_marks_them_stale() {
    let (mut store, n, rect) = scene();
    let refs = narrative::references_to(store.tree(), rect);
    assert_eq!(refs.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(), ["mention", "value"]);
    assert!(refs.iter().all(|r| r.narrative == n && !r.stale));
    store.apply(tx("delete rect", vec![Op::Delete { id: rect }])).unwrap();
    assert!(narrative::references_to(store.tree(), rect).iter().all(|r| r.stale));
}

#[test]
fn the_model_reads_markdown_with_block_ids() {
    let (store, n, rect) = scene();
    let view = store.view(&ViewQuery { connections: Vec::new(), omit_defaults: false, relation: Default::default(), scope: None, fidelity: Fidelity::Full, depth: None, expand: vec![] }).unwrap();
    let first = narrative::blocks(store.tree(), n)[0].0;
    assert!(view.contains(&format!("<narrative id=\"{n}\" name=\"lesson\" count=\"3\">")), "{view}");
    assert!(view.contains(&format!("[{first}] # A lesson")), "{view}");
    assert!(view.contains(&format!("The :e[box]{{{rect}}} is :val{{{rect}.size.w digits=0}} wide.")), "{view}");
    // And the value it shows evaluates through the reactive graph.
    let m = &narrative::blocks(store.tree(), n)[1].1.marks[1];
    let e = Expr::parse(&narrative::value_expr(m).unwrap()).unwrap();
    assert_eq!(e.eval(&|l| store.resolved(l.node, l.path)).unwrap(), Value::Str("40".into()));
}

// ---- reading (narrative-panel.md §10) ---------------------------------------

fn page_and_text(text: &str) -> Result<(Store, NodeId), String> {
    let mut store = Store::new();
    let xml = format!(r##"<edit>
        <composition id="$c" name="springs" dims="2d"><let name="pitch" id="$p" value="2" names='{{"wide": 5}}'/><let name="gap" value="5"/><let name="slow" value="0" pace="2"/><let name="running" id="$run" value="false"/><accumulate id="$angle" name="angle" initial="0" next="{{= $angle + ($run ? 10 : 0) * $angle.accumulate.dt}}"/>
          <rect name="bar" x="0" y="0" w="10" h="10" color="#000000"/><rect name="ruler" x="0" y="20" w="{{= 40 * $p}}" h="4"/></composition>
        <clip in="$c" id="$k" name="fall" start="0" prop="transform2d.y"><key t="0" value="0" easing="linear"/><key t="4" value="100"/></clip>
        <narrative id="$n" name="a story"/><write narrative="$n">{text}</write></edit>"##);
    let (tx, _) = iron_document::edit::transaction(&mut store, &xml, "t", Actor::Model)?;
    store.apply(tx).map_err(|e| format!("{e:?}"))?;
    let n = narrative::find(store.tree(), "a story").unwrap();
    Ok((store, n))
}
fn at(store: &Store, name: &str, leaf: &str) -> Value {
    let doc = store.tree();
    let page = doc.roots_named("springs")[0];
    let id = *doc.children(page).iter().find(|&&c| doc.get::<facet::Name>(c).and_then(|n| n.text.constant()).and_then(Value::as_str) == Some(name)).unwrap();
    store.resolved(id, leaf.parse().unwrap()).unwrap()
}
fn num(store: &Store, name: &str, leaf: &str) -> f64 { at(store, name, leaf).as_f64().unwrap() }
const STORY: &str = "::view[A page.]{show=springs gap=6}\n\n:go[Pull.]{pitch=3} It follows. :go[And :e[the bar]{bar} is red.]{bar.fill=#ff0000 bar.x=40 focus=\"bar ruler\"}\n\n:go[Pull more.]{pitch=wide}";
fn says(store: &Store, n: NodeId) -> Vec<String> { reading::story(store.tree(), n).steps.into_iter().map(|s| s.says).collect() }
fn spans(store: &Store, n: NodeId) -> Vec<String> { reading::story(store.tree(), n).changes.iter().map(|c| format!("{} {} {}-{}", c.what, c.to, c.start, c.end)).collect() }

#[test]
fn what_stands_at_a_step_is_the_document_and_all_that_the_text_changed_up_to_there() {
    use reading::How;
    let (mut store, n) = page_and_text(STORY).unwrap();
    let was = store.save();
    assert_eq!(says(&store, n), ["pitch 3", "bar.fill #ff0000, bar.x 40", "pitch wide"]);
    let both = |s: &Store| (num(s, "pitch", "let.value"), num(s, "bar", "transform2d.x"));
    let (_, long) = store.read_to(n, 0, How::Play).unwrap();
    assert_eq!(long, 0.9, "the player's own pace: the text knows of no seconds");
    store.advance(10.); // the first frame: it begins
    assert_eq!((num(&store, "pitch", "let.value"), num(&store, "gap", "let.value")), (2., 6.), "a view block changes it at once");
    store.advance(10.45);
    let half = num(&store, "pitch", "let.value");
    assert!((half - 2.5).abs() < 1e-9 && (num(&store, "ruler", "size.w") - 100.).abs() < 1e-6, "what reads it follows: {half}");
    // The reader is quicker: on from where they stand, through all that lies between.
    store.read_to(n, 2, How::On).unwrap();
    store.advance(10.5);
    assert!((num(&store, "pitch", "let.value") - half).abs() < 1e-9);
    store.advance(12.);
    assert_eq!((both(&store), store.is_reading()), ((5., 40.), false));
    // Back: exactly what stood there, and what was not changed yet is the document's.
    store.read_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(both(&store), (3., 0.));
    store.read_to(n, -1, How::At(1.)).unwrap();
    assert_eq!((num(&store, "pitch", "let.value"), num(&store, "gap", "let.value")), (2., 6.));
    // A hand goes along the words, to and fro and over the end of one step into the next.
    for (step, far, pitch, x) in [(0, 0.5, 2.5, 0.), (1, 0.5, 3., 20.), (1, 1., 3., 40.), (2, 0., 3., 40.), (2, 0.5, 4., 40.), (0, 0.5, 2.5, 0.)] {
        store.read_to(n, step, How::At(far)).unwrap();
        assert_eq!(both(&store), (pitch, x), "{step} {far}");
    }
    store.stop_reading();
    assert_eq!(num(&store, "gap", "let.value"), 5.);
    assert_eq!(store.save(), was, "reading writes nothing");
}

#[test]
fn a_change_goes_on_until_a_later_step_and_others_happen_meanwhile() {
    use reading::How;
    // The ball rolls from the first sentence to the last, and turns red on its way.
    let text = "::view{show=springs}\n\n:go[It starts to roll.]{bar.x=90 until=stops}\n\n:go[It turns red.]{bar.fill=#ff0000}\n\n:go[It stops.]{as=stops}";
    let (mut store, n) = page_and_text(text).unwrap();
    assert_eq!(spans(&store, n), ["bar.x 90 0-3", "bar.fill #ff0000 1-2"]);
    let x = |s: &mut Store, step, far| { s.read_to(n, step, How::At(far)).unwrap(); num(s, "bar", "transform2d.x") };
    let (a, b, c) = (x(&mut store, 0, 1.), x(&mut store, 1, 1.), x(&mut store, 2, 1.));
    assert!(0. < a && a < b && b < c && c == 90. && x(&mut store, 1, 0.) == a, "{a} {b} {c}");
    assert_eq!(x(&mut store, 1, 0.5), 45.);
    // Another order of the text is another order of what happens.
    let (store, n) = page_and_text("::view{show=springs}\n\n:go[It turns red.]{bar.fill=#ff0000}\n\n:go[It rolls]{bar.x=90 until=stops} and :go[stops.]{as=stops}").unwrap();
    assert_eq!(spans(&store, n), ["bar.fill #ff0000 0-1", "bar.x 90 1-3"]);
    // Steps in a step: it lies across those that are in it. What begins later on the same thing takes it from there.
    let text = "::view{show=springs}\n\n:go[First :go[one]{gap=1}, then :go[another]{pitch=8}, then :go[a third]{gap=2}.]{pitch=5}";
    let (mut store, n) = page_and_text(text).unwrap();
    assert_eq!(spans(&store, n), ["pitch 5 0-3", "gap 1 0-1", "pitch 8 1-2", "gap 2 2-3"]);
    assert_eq!(reading::story(store.tree(), n).steps.iter().map(|s| s.words.as_str()).collect::<Vec<_>>(), ["one", "another", "a third"]);
    let mut pitch = |step, far| { store.read_to(n, step, How::At(far)).unwrap(); num(&store, "pitch", "let.value") };
    let at_one = pitch(0, 1.);
    assert!(2. < at_one && at_one < 5. && pitch(1, 0.) == at_one, "{at_one}");
    assert!((pitch(1, 0.5) - (at_one + 8.) / 2.).abs() < 1e-9);
    assert_eq!((pitch(1, 1.), pitch(2, 1.)), (8., 8.));
    let md = narrative::to_markdown(store.tree(), n, false);
    assert_eq!(md.trim_end(), text);
}

#[test]
fn what_goes_on_by_itself_goes_on_whatever_step_is_read_until_the_text_has_it_off() {
    use reading::How;
    let text = "::view{show=springs}\n\n:go[The engine runs.]{running=true until=off}\n\n:go[The clutch opens,]{gap=9} :go[and closes.]{gap=5}\n\n:go[Switch it off.]{as=off}";
    let (mut store, n) = page_and_text(text).unwrap();
    assert!(reading::story(store.tree(), n).changes[0].held);
    let mut now = 0.;
    let mut turned = |s: &mut Store| { let was = num(s, "angle", "accumulate.value"); for _ in 0..10 { now += 0.05; s.advance(now); } num(s, "angle", "accumulate.value") - was };
    assert_eq!(turned(&mut store), 0.);
    store.read_to(n, 0, How::At(1.)).unwrap();
    assert!(turned(&mut store) > 3., "while the reader waits");
    store.read_to(n, 1, How::At(0.5)).unwrap();
    assert!(turned(&mut store) > 3. && num(&store, "gap", "let.value") == 7., "and while something else is looked at half way");
    store.read_to(n, 3, How::At(1.)).unwrap();
    assert_eq!((at(&store, "running", "let.value"), turned(&mut store)), (Value::Bool(false), 0.), "then it is as it was");
    store.read_to(n, 2, How::At(0.)).unwrap();
    assert!(turned(&mut store) > 3.);
}

#[test]
fn what_someone_writes_while_it_is_read_is_theirs_until_a_later_step_takes_it() {
    use reading::How;
    let (mut store, n) = page_and_text(STORY).unwrap();
    store.read_to(n, 0, How::At(1.)).unwrap();
    let pitch = { let doc = store.tree(); *doc.children(doc.roots_named("springs")[0]).iter().find(|&&c| doc.get::<facet::Name>(c).unwrap().text.constant().and_then(Value::as_str) == Some("pitch")).unwrap() };
    let v: facet::LeafPath = "let.value".parse().unwrap();
    assert!(!store.handle(pitch, v).is_locked(), "a hand can take it");
    store.preview(pitch, v, Value::Number(4.));
    assert_eq!(num(&store, "ruler", "size.w"), 160.);
    store.commit_gesture("drag", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(num(&store, "pitch", "let.value"), 4.);
    store.read_to(n, 1, How::Play).unwrap();
    store.advance(1.);
    store.advance(9.);
    assert_eq!((num(&store, "pitch", "let.value"), num(&store, "bar", "transform2d.x")), (4., 40.), "a step that changes something else leaves it");
    store.read_to(n, 2, How::Play).unwrap();
    store.advance(10.);
    assert_eq!(num(&store, "pitch", "let.value"), 4., "it goes on from there");
    store.advance(12.);
    assert_eq!(num(&store, "pitch", "let.value"), 5.);
    store.undo(0).unwrap().unwrap();
    assert_eq!(num(&store, "pitch", "let.value"), 2., "an undo is a write like any other");
}

#[test]
fn what_has_a_pace_says_how_long_a_step_is_and_a_step_can_play_the_page_s_timeline() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[Slowly.]{slow=6}\n\n:go[Down.]{time=2}\n\n:go[To its end.]{time=fall}\n\n:go[And nothing.]{as=end}").unwrap();
    let page = store.tree().roots_named("springs")[0];
    assert_eq!(store.read_to(n, 0, How::Play).unwrap().1, 3., "6 at 2 a second");
    store.advance(1.);
    store.advance(2.);
    assert_eq!(num(&store, "slow", "let.value"), 2., "and evenly");
    assert_eq!(store.read_to(n, 1, How::Play).unwrap().1, 2.);
    store.advance(3.);
    store.advance(4.);
    assert_eq!(store.playhead(page), 1.);
    store.read_to(n, 2, How::At(0.5)).unwrap();
    assert_eq!(store.playhead(page), 3.);
    assert_eq!(store.read_to(n, 3, How::Play).unwrap().1, 0., "nothing to wait for");
    assert_eq!(store.playhead(page), 4.);
    // A view block changes what it shows even where no step follows.
    let (mut store, n) = page_and_text("::view{show=springs pitch=3}\n\n:val{gap digits=1}").unwrap();
    store.read_to(n, 0, How::At(0.)).unwrap();
    assert_eq!(num(&store, "pitch", "let.value"), 3.);
    assert!(store.read_to(n, 1, How::At(0.)).is_err());
}

#[test]
fn a_text_that_speaks_of_what_is_not_there_is_refused_and_says_why() {
    for (text, why) in [
        ("::view{show=spring}", "no page is called \"spring\""),
        ("::view{show=springs}\n\n:go[x]{pich=3}", "nothing on the page is called \"pich\""),
        ("::view{show=springs}\n\n:go[x]{pitch=far}", "its values with a name: wide"),
        ("::view{show=springs}\n\n:go[x]{time=far}", "no clip of the page"),
        ("::view{show=springs}\n\n:go[x]{ruler.width=3}", "a formula works it out"),
        ("::view{show=springs}\n\n:go[x]{bar=3}", "say which of its properties"),
        ("::view{show=springs}\n\n:go[x]{bar.colour=3}", "is not a field of rect"),
        ("::view{show=springs}\n\nThe :e[bat]{bat}.", "called \"bat\""),
        ("::view{show=springs}\n\n:go[x]{pitch=3 until=then}", "no step has that name"),
        ("::view{show=springs}\n\n:go[x]{pitch=3 dur=2}", "nothing on the page is called \"dur\""),
    ] {
        let e = page_and_text(text).err().unwrap_or_else(|| panic!("{text} was taken"));
        assert!(e.contains(why), "{text}: {e}");
    }
    // An end that comes before its beginning is told where the text is read: the order can change at any time.
    let (store, n) = page_and_text("::view{show=springs}\n\n:go[x]{as=then}\n\n:go[y]{pitch=3 until=then}").unwrap();
    assert_eq!(reading::story(store.tree(), n).steps[1].errors, ["until=then: that step is before it"]);
    // Names became ids, so a thing can be called something else; and the text reads back.
    let (store, n) = page_and_text(STORY).unwrap();
    let ids = narrative::blocks(store.tree(), n).into_iter().map(|(_, c)| c).collect::<Vec<_>>();
    assert!(ids[1].marks[0].set.keys().any(|k| k.starts_with('#')), "{ids:?}");
    let md = narrative::to_markdown(store.tree(), n, false);
    assert_eq!(md.trim_end(), STORY, "it reads as it was written");
    let mut again = narrative::parse_markdown(&md);
    assert_eq!(reading::resolve(store.tree(), &mut again, None, None), Vec::<String>::new());
    assert_eq!(again, ids);
}
