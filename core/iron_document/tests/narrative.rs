//! plans/specs/narrative-panel.md phase 1: narratives as nodes. Block edits
//! become one transaction that undo reverses; content survives save and
//! load; the span index finds mentions and marks them stale when their
//! target goes; the model's view reads the narrative as markdown.

use crate::page::Count;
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
    let text = narrative::parse_markdown(&format!("# A lesson\n\nThe :e[box]{{{rect}}} is :val{{{rect}.size.w digits=0}} wide.\n\n- a point"));
    let n = store.authored().next_id();
    let mut name = facet::Name::default();
    name.text = Slot::Const(Value::Str("lesson".into()));
    store.apply(tx("add narrative", vec![Op::Create { id: n, ty: TypeId::lookup("narrative").unwrap(), parent: None, order: OrderKey::after(&store.tree().live(page).unwrap().order), facets: vec![name.wrap()] }])).unwrap();
    let edits: Vec<Edit> = text.blocks.into_iter().enumerate().map(|(i, block)| Edit::Insert { key: format!("k{i}"), after: i.checked_sub(1).map(|i| format!("k{i}")), block }).collect();
    let ops = narrative::plan(store.tree(), n, &edits, &text.said, Default::default()).unwrap().ops;
    store.apply(tx("its words", ops)).unwrap();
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
    let planned = narrative::plan(store.tree(), n, &edits, &[], Default::default()).unwrap();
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
    let err = |e: Edit| narrative::plan(doc, n, &[e], &[], Default::default()).unwrap_err();
    assert!(err(Edit::Delete { id: rect.to_string() }).contains("not a block"));
    assert!(err(Edit::Insert { key: "k".into(), after: None, block: BlockContent { kind: "table".into(), ..Default::default() } }).contains("unknown block kind"));
    let mut b = BlockContent::paragraph("ab");
    b.marks.push(narrative::Mark { kind: "strong".into(), start: 1, end: 9, ..Default::default() });
    assert!(err(Edit::Insert { key: "k".into(), after: None, block: b }).contains("outside the text"));
    assert!(narrative::plan(doc, rect, &[], &[], Default::default()).unwrap_err().contains("not a live narrative"));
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
        <composition id="$c" name="springs" dims="2d"><let name="pitch" id="$p" value="2" names='{{"wide": 5}}'/><let name="gap" value="5"/><let name="word" value="idle"/><let name="slow" value="0" pace="2"/><let name="running" id="$run" value="false"/><accumulate id="$angle" name="angle" initial="0" next="{{= $angle + ($run ? 10 : 0) * $angle.accumulate.dt}}"/>
          <rect name="bar" id="$bar" x="0" y="0" w="10" h="10" color="#000000"/><rect name="ruler" x="0" y="20" w="{{= 40 * $p}}" h="4"/></composition>
        <clip in="$c" id="$k" name="fall" start="0" prop="transform2d.y"><key t="0" value="0" easing="linear"/><key t="4" value="100"/></clip><link from="$k" to="$bar" rel="animates"/>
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
fn says(store: &Store, n: NodeId) -> Vec<String> { timed(store, n).into_iter().map(|s| s.says).collect() }
fn spans(store: &Store, n: NodeId) -> Vec<String> { let s = line::story(store.tree(), n); s.changes.iter().map(|c| format!("{} {} {}-{}", c.what, c.to, s.count(c.start), s.count(c.end))).collect() }
/// What the steps that take their time say, and what is wrong with them.
fn timed(store: &Store, n: NodeId) -> Vec<line::Step> { line::story(store.tree(), n).steps.into_iter().filter(|s| !s.cut).collect() }
fn words(store: &Store, n: NodeId) -> Vec<String> { let w = narrative::words(store.tree(), n); timed(store, n).iter().map(|s| w.get(&s.id).map_or(String::new(), |w| w.1.clone())).collect() }

#[test]
fn what_stands_at_a_step_is_the_document_and_all_that_the_text_changed_up_to_there() {
    use reading::How;
    let (mut store, n) = page_and_text(STORY).unwrap();
    let was = store.save();
    assert_eq!(says(&store, n), ["pitch 3", "bar.fill #ff0000, bar.x 40", "pitch wide"]);
    let both = |s: &Store| (num(s, "pitch", "let.value"), num(s, "bar", "transform2d.x"));
    let (_, long) = store.go_to(n, 0, How::Play).unwrap();
    assert_eq!(long, 0.9, "the player's own pace: the text knows of no seconds");
    store.advance(10.); // the first frame: it begins
    assert_eq!((num(&store, "pitch", "let.value"), num(&store, "gap", "let.value")), (2., 6.), "a view block changes it at once");
    store.advance(10.45);
    let half = num(&store, "pitch", "let.value");
    assert!((half - 2.5).abs() < 1e-9 && (num(&store, "ruler", "size.w") - 100.).abs() < 1e-6, "what reads it follows: {half}");
    // The reader is quicker: on from where they stand, through all that lies between.
    store.go_to(n, 2, How::On).unwrap();
    store.advance(10.5);
    assert!((num(&store, "pitch", "let.value") - half).abs() < 1e-9);
    store.advance(12.);
    assert_eq!((both(&store), store.is_reading()), ((5., 40.), false));
    // Back: exactly what stood there, and what was not changed yet is the document's.
    store.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(both(&store), (3., 0.));
    store.go_to(n, -1, How::At(1.)).unwrap();
    assert_eq!((num(&store, "pitch", "let.value"), num(&store, "gap", "let.value")), (2., 6.));
    // A hand goes along the words, to and fro and over the end of one step into the next.
    for (step, far, pitch, x) in [(0, 0.5, 2.5, 0.), (1, 0.5, 3., 20.), (1, 1., 3., 40.), (2, 0., 3., 40.), (2, 0.5, 4., 40.), (0, 0.5, 2.5, 0.)] {
        store.go_to(n, step, How::At(far)).unwrap();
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
    let text = "::view{show=springs}\n\n:go[It starts to roll.]{bar.x=90 over=stops}\n\n:go[It turns red.]{bar.fill=#ff0000}\n\n:go[It stops.]{as=stops}";
    let (mut store, n) = page_and_text(text).unwrap();
    assert_eq!(spans(&store, n), ["bar.x 90 0-3", "bar.fill #ff0000 1-2"]);
    let x = |s: &mut Store, step, far| { s.go_to(n, step, How::At(far)).unwrap(); num(s, "bar", "transform2d.x") };
    let (a, b, c) = (x(&mut store, 0, 1.), x(&mut store, 1, 1.), x(&mut store, 2, 1.));
    assert!(0. < a && a < b && b < c && c == 90. && x(&mut store, 1, 0.) == a, "{a} {b} {c}");
    assert_eq!(x(&mut store, 1, 0.5), 45.);
    // Another order of the text is another order of what happens.
    let (store, n) = page_and_text("::view{show=springs}\n\n:go[It turns red.]{bar.fill=#ff0000}\n\n:go[It rolls]{bar.x=90 over=stops} and :go[stops.]{as=stops}").unwrap();
    assert_eq!(spans(&store, n), ["bar.fill #ff0000 0-1", "bar.x 90 1-3"]);
    // Steps in a step: it lies across those that are in it. What begins later on the same thing lies over it.
    let text = "::view{show=springs}\n\n:go[First :go[one]{gap=1}, then :go[another]{pitch=8}, then :go[a third]{gap=2}.]{pitch=5}";
    let (mut store, n) = page_and_text(text).unwrap();
    assert_eq!(spans(&store, n), ["pitch 5 0-3", "gap 1 0-1", "pitch 8 1-2", "gap 2 2-3"]);
    assert_eq!(words(&store, n), ["one", "another", "a third"]);
    let mut pitch = |step, far| { store.go_to(n, step, How::At(far)).unwrap(); num(&store, "pitch", "let.value") };
    let at_one = pitch(0, 1.);
    assert!(2. < at_one && at_one < 5. && pitch(1, 0.) == at_one, "{at_one}");
    // It lies over the other, which goes on beneath: 5 is half way from 2 at the middle of the three.
    assert!((pitch(1, 0.5) - (3.5 + 8.) / 2.).abs() < 1e-9);
    assert_eq!((pitch(1, 1.), pitch(2, 1.)), (8., 8.));
    let md = narrative::to_markdown(store.tree(), n, line::Form::Export);
    assert_eq!(md.trim_end(), text);
}

#[test]
fn what_goes_on_by_itself_goes_on_whatever_step_is_read_until_the_text_has_it_off() {
    use reading::How;
    let text = "::view{show=springs}\n\n:go[The engine runs.]{running=true until=off}\n\n:go[The clutch opens,]{gap=9} :go[and closes.]{gap=5}\n\n:go[Switch it off.]{as=off}";
    let (mut store, n) = page_and_text(text).unwrap();
    assert_eq!(line::story(store.tree(), n).changes[0].back, Some((4, 5)));
    let mut now = 0.;
    let mut turned = |s: &mut Store| { let was = num(s, "angle", "accumulate.value"); for _ in 0..10 { now += 0.05; s.advance(now); } num(s, "angle", "accumulate.value") - was };
    assert_eq!(turned(&mut store), 0.);
    store.go_to(n, 0, How::At(1.)).unwrap();
    assert!(turned(&mut store) > 3., "while the reader waits");
    store.go_to(n, 1, How::At(0.5)).unwrap();
    assert!(turned(&mut store) > 3. && num(&store, "gap", "let.value") == 7., "and while something else is looked at half way");
    store.go_to(n, 3, How::At(1.)).unwrap();
    assert_eq!((at(&store, "running", "let.value"), turned(&mut store)), (Value::Bool(false), 0.), "then it is as it was");
    store.go_to(n, 2, How::At(0.)).unwrap();
    assert!(turned(&mut store) > 3.);
}

#[test]
fn what_someone_tries_while_it_is_read_is_seen_until_a_later_step_takes_it() {
    use reading::How;
    let (mut store, n) = page_and_text(STORY).unwrap();
    store.go_to(n, 0, How::At(1.)).unwrap();
    let pitch = { let doc = store.tree(); *doc.children(doc.roots_named("springs")[0]).iter().find(|&&c| doc.get::<facet::Name>(c).unwrap().text.constant().and_then(Value::as_str) == Some("pitch")).unwrap() };
    let v: facet::LeafPath = "let.value".parse().unwrap();
    assert!(!store.handle(pitch, v).is_locked(), "a hand can take it");
    store.preview(pitch, v, Value::Number(4.));
    assert_eq!(num(&store, "ruler", "size.w"), 160.);
    let was = store.save();
    assert!(store.commit_gesture("drag", Actor::Human, 0).is_none(), "nothing is saved");
    assert_eq!((num(&store, "pitch", "let.value"), store.save()), (4., was));
    store.go_to(n, 1, How::Play).unwrap();
    store.advance(1.);
    store.advance(9.);
    assert_eq!((num(&store, "pitch", "let.value"), num(&store, "bar", "transform2d.x")), (4., 40.), "a step that changes something else leaves it");
    store.go_to(n, 2, How::Play).unwrap();
    store.advance(10.);
    assert_eq!(num(&store, "pitch", "let.value"), 4., "it goes on from there");
    store.advance(12.);
    assert_eq!(num(&store, "pitch", "let.value"), 5.);
    assert!(!store.untry(), "it has been let go of");
}

#[test]
fn what_has_a_pace_says_how_long_a_step_is_and_a_step_can_play_the_page_s_timeline() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[Slowly.]{slow=6}\n\n:go[Down.]{time=2}\n\n:go[To its end.]{time=fall}\n\n:go[And nothing.]{as=end}").unwrap();
    let page = store.tree().roots_named("springs")[0];
    assert_eq!(store.go_to(n, 0, How::Play).unwrap().1, 3., "6 at 2 a second");
    store.advance(1.);
    store.advance(2.);
    assert_eq!(num(&store, "slow", "let.value"), 2., "and evenly");
    assert_eq!(store.go_to(n, 1, How::Play).unwrap().1, 2.);
    store.advance(3.);
    store.advance(4.);
    assert_eq!(store.playhead(page), 1.);
    store.go_to(n, 2, How::At(0.5)).unwrap();
    assert_eq!(store.playhead(page), 3.);
    assert_eq!(store.go_to(n, 3, How::Play).unwrap().1, 0., "nothing to wait for");
    assert_eq!(store.playhead(page), 4.);
    // A view block changes what it shows even where no step follows.
    let (mut store, n) = page_and_text("::view{show=springs pitch=3}\n\n:val{gap digits=1}").unwrap();
    store.go_to(n, -1, How::At(0.)).unwrap();
    assert_eq!(num(&store, "pitch", "let.value"), 3.);
    assert!(store.read_to(n, Some(n), How::At(0.)).is_err());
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
    assert_eq!(timed(&store, n)[1].errors, ["pitch until=then: that step begins before it has come"]);
    // Names became ids, so a thing can be called something else; and the text reads back.
    let (store, n) = page_and_text(STORY).unwrap();
    let md = narrative::to_markdown(store.tree(), n, line::Form::Export);
    assert_eq!(md.trim_end(), STORY, "it reads as it was written");
    assert_eq!(narrative::create_ops(store.tree(), "again", narrative::parse_markdown(&md)).unwrap().2, Vec::<String>::new());
}

fn id_of(store: &Store, name: &str) -> NodeId {
    let doc = store.tree();
    let page = doc.roots_named("springs")[0];
    let inside = |p: NodeId| doc.children(p).to_vec().into_iter().find(|&c| doc.get::<facet::Name>(c).and_then(|n| n.text.constant()).and_then(Value::as_str) == Some(name));
    inside(page).or_else(|| doc.children(page).iter().find_map(|&c| inside(c))).unwrap_or_else(|| panic!("{name}"))
}
fn edit(store: &mut Store, xml: &str) {
    let (tx, _) = iron_document::edit::transaction(store, xml, "t", Actor::Model).unwrap();
    store.apply(tx).unwrap();
}
const PITCH: &str = "let.value";
fn pitch(s: &Store) -> f64 { num(s, "pitch", PITCH) }

#[test]
fn the_same_place_is_the_same_picture_whatever_way_one_came_and_a_page_gets_its_time_back() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[One]{pitch=3} :go[Two]{time=fall}").unwrap();
    let page = store.tree().roots_named("springs")[0];
    store.set_playhead(page, 0.75);
    let y = |s: &Store| num(s, "bar", "transform2d.y");
    store.go_to(n, 0, How::At(1.)).unwrap();
    let first = (store.playhead(page), y(&store));
    store.go_to(n, 1, How::At(1.)).unwrap();
    assert_eq!((store.playhead(page), y(&store)), (4., 100.));
    store.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!((store.playhead(page), y(&store)), first, "back is back");
    store.go_to(n, 1, How::At(1.)).unwrap();
    store.stop_reading();
    assert_eq!(store.playhead(page), 0.75, "nothing is read: it stands where it did");
    // Someone moves it meanwhile: that is tried too.
    store.go_to(n, 1, How::At(1.)).unwrap();
    store.set_playhead(page, 2.);
    assert_eq!(store.playhead(page), 2.);
    store.stop_reading();
    assert_eq!(store.playhead(page), 0.75);
}

#[test]
fn a_text_that_is_edited_while_it_is_read_is_read_as_it_is_now() {
    use reading::How;
    let one = "::view{show=springs}\n\n:go[One.]{gap=1}\n\n:go[Two.]{pitch=3}";
    let write = |s: &mut Store, n: NodeId, text: &str| edit(s, &format!(r#"<edit><write narrative="{n}" after="all">{text}</write></edit>"#));
    let (mut store, n) = page_and_text(one).unwrap();
    store.go_to(n, 1, How::At(1.)).unwrap();
    // Its value is another; the undo brings back the old one.
    let (block, two) = (narrative::blocks(store.tree(), n)[2].0, store.step(n, 1).unwrap().unwrap());
    edit(&mut store, &format!(r#"<edit><rewrite block="{block}">:go[Two.]{{{two} pitch=9}}</rewrite></edit>"#));
    assert_eq!(pitch(&store), 9.);
    store.undo(0).unwrap().unwrap();
    assert_eq!(pitch(&store), 3.);
    // Another step before it: the reader stays with the words they are at.
    let first = narrative::blocks(store.tree(), n)[0].0;
    edit(&mut store, &format!(r#"<edit><write narrative="{n}" after="{first}">:go[Zero.]{{bar.x=7}}</write></edit>"#));
    assert_eq!((store.read_place(n), pitch(&store), num(&store, "bar", "transform2d.x")), (Some((2, 1.)), 3., 7.));
    // It goes while it plays: what it did goes with it, and nothing goes on.
    store.go_to(n, 2, How::Play).unwrap();
    store.advance(1.);
    store.advance(1.3);
    assert!(2. < pitch(&store) && pitch(&store) < 3.);
    edit(&mut store, &format!(r##"<edit><delete id="{two}"/></edit>"##));
    store.advance(1.4);
    assert_eq!((pitch(&store), num(&store, "gap", PITCH), store.is_reading()), (2., 1., false));
    // Its words go: it still happens. Its line goes: nothing does.
    write(&mut store, n, "No steps.");
    assert_eq!((num(&store, "gap", PITCH), num(&store, "bar", "transform2d.x")), (1., 7.));
    let line = line::line_of(store.tree(), n).unwrap();
    edit(&mut store, &format!(r#"<edit><delete id="{line}"/></edit>"#));
    assert_eq!((num(&store, "gap", PITCH), num(&store, "bar", "transform2d.x")), (5., 0.));
    // The whole text goes.
    let (mut store, n) = page_and_text(one).unwrap();
    store.go_to(n, 1, How::Play).unwrap();
    store.advance(1.);
    edit(&mut store, &format!(r#"<edit><delete id="{n}"/></edit>"#));
    store.advance(3.);
    assert_eq!((pitch(&store), store.read_now()), (2., None));
    // What it speaks of goes, and comes back.
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[One.]{bar.x=40}").unwrap();
    store.go_to(n, 0, How::At(1.)).unwrap();
    let bar = id_of(&store, "bar");
    edit(&mut store, &format!(r#"<edit><delete id="{bar}"/></edit>"#));
    let errors = |s: &Store| timed(s, n)[0].errors.len();
    assert_eq!(errors(&store), 1);
    store.undo(0).unwrap().unwrap();
    assert_eq!((errors(&store), num(&store, "bar", "transform2d.x")), (0, 40.));
}

#[test]
fn a_step_is_played_to_its_end_wherever_what_it_moves_stands() {
    use reading::How;
    // A param beside all pages, which is on none.
    let mut store = Store::new();
    edit(&mut store, r##"<edit><let id="$h" name="heat" value="0"/><composition name="springs" dims="2d"><rect name="bar" x="{= $h}" y="0" w="1" h="1"/></composition>
        <narrative id="$n" name="a story"/><write narrative="$n">::view{show=springs}

:go[Up.]{heat=10}</write></edit>"##);
    let n = narrative::find(store.tree(), "a story").unwrap();
    assert!(store.go_to(n, 0, How::Play).unwrap().1 > 0.);
    let mut now = 1.;
    while store.is_reading() {
        assert!(store.advance(now).wake.continuous, "another frame is asked for at {now}");
        now += 0.1;
        assert!(now < 5.);
    }
    let heat = store.tree().roots_named("heat")[0];
    assert_eq!(store.resolved(heat, PITCH.parse().unwrap()), Some(Value::Number(10.)));
}

#[test]
fn what_a_hand_lets_go_of_stays_where_it_was_let_go() {
    use reading::How;
    let v: facet::LeafPath = PITCH.parse().unwrap();
    let drag = |store: &mut Store, to: f64| {
        let p = id_of(store, "pitch");
        store.preview(p, v, Value::Number(to));
        let _ = store.commit_gesture("drag", Actor::Human, 0);
    };
    // Over what a view block set, before the first step.
    let (mut store, n) = page_and_text("::view{show=springs pitch=8}\n\n:go[One.]{gap=1}\n\n:go[Two.]{pitch=6}").unwrap();
    store.go_to(n, -1, How::At(1.)).unwrap();
    assert_eq!(pitch(&store), 8.);
    drag(&mut store, 4.);
    assert_eq!(pitch(&store), 4.);
    store.go_to(n, 0, How::At(1.)).unwrap();
    assert_eq!(pitch(&store), 4.);
    store.go_to(n, 1, How::At(0.5)).unwrap();
    assert_eq!(pitch(&store), 5., "a later step takes it from there");
    // Back to what the document says already, which writes nothing.
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[One.]{pitch=8}").unwrap();
    store.go_to(n, 0, How::At(1.)).unwrap();
    drag(&mut store, 2.);
    assert_eq!(pitch(&store), 2.);
    store.go_to(n, 0, How::Play).unwrap();
    store.advance(1.);
    store.advance(3.);
    assert_eq!(pitch(&store), 8., "read again, it happens again");
}

#[test]
fn what_went_on_until_here_leaves_what_lies_beneath_it_now() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[One]{word=warm until=last} :go[Two]{word=hot until=middle} :go[Three]{as=middle} :go[Four]{as=last}").unwrap_or_else(|e| panic!("{e}"));
    let words: Vec<Value> = (0..4).map(|i| { store.go_to(n, i, How::At(1.)).unwrap(); at(&store, "word", PITCH) }).collect();
    assert_eq!(words.iter().map(|v| v.as_str().unwrap()).collect::<Vec<_>>(), ["warm", "hot", "warm", "idle"]);
}

#[test]
fn a_property_that_a_shape_has_not_got_yet_begins_as_it_is_seen() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[Fade.]{bar.opacity=0.25}").unwrap();
    let mut seen = |far| { store.go_to(n, 0, How::At(far)).unwrap(); store.resolved(id_of(&store, "bar"), "appearance.opacity".parse().unwrap()).and_then(|v| v.as_f64()) };
    assert_eq!((seen(0.).unwrap_or(1.), seen(0.5), seen(1.)), (1., Some(0.625), Some(0.25)));
    // An agent gives it one while it is read: that is beneath the text.
    let bar = id_of(&store, "bar");
    edit(&mut store, &format!(r#"<edit><set id="{bar}" opacity="0.9"/></edit>"#));
    let mut seen = |far| { store.go_to(n, 0, How::At(far)).unwrap(); store.resolved(bar, "appearance.opacity".parse().unwrap()).and_then(|v| v.as_f64()).unwrap() };
    assert!((seen(0.) - 0.9).abs() < 1e-9 && (seen(0.5) - 0.575).abs() < 1e-9 && seen(1.) == 0.25);
}

#[test]
fn going_back_over_a_property_that_a_shape_has_not_got_is_told_to_who_draws_it() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[Turn.]{pitch=3} :go[Fade.]{bar.opacity=0.25}").unwrap();
    let bar = iron_document::expr::Leaf { node: id_of(&store, "bar"), path: "appearance.opacity".parse().unwrap() };
    let mut told = |step| { store.go_to(n, step, How::At(1.)).unwrap(); store.take_changes().values.contains(&bar) };
    assert_eq!((told(0), told(1), told(0), told(1), told(0)), (false, true, true, true, true));
}

#[test]
fn a_clip_can_be_called_something_else_and_any_sign_can_be_in_a_value() {
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[Down.]{time=fall}").unwrap();
    let clip = id_of(&store, "fall");
    edit(&mut store, &format!(r#"<edit><set id="{clip}" name="tumble"/></edit>"#));
    assert_eq!((timed(&store, n)[0].errors.len(), line::story(store.tree(), n).changes[0].to.as_str()), (0, "tumble"));
    assert!(narrative::to_markdown(store.tree(), n, line::Form::Export).contains("time=tumble"));
    let text = "::view{show=springs}\n\n:go[a :go[b]{word=\"x] {y} \\\"z\\\"\"} c]{gap=1}";
    let (store, n) = page_and_text(text).unwrap();
    assert_eq!(line::story(store.tree(), n).changes[1].to, "x] {y} \"z\"");
    let md = narrative::to_markdown(store.tree(), n, line::Form::Export);
    assert_eq!(narrative::parse_markdown(&md).said, narrative::parse_markdown(text).said, "{md}");
    for (text, why) in [
        (":go[x]{focus=#999}", "#999 is gone"),
        (":val{#999.let.value}", "is gone"),
        (":go[x]{time=inf}", "no time in seconds"),
    ] {
        let e = page_and_text(&format!("::view{{show=springs}}\n\n{text}")).err().unwrap_or_else(|| panic!("{text} was taken"));
        assert!(e.contains(why), "{text}: {e}");
    }
    let (store, n) = page_and_text("::view{show=springs}\n\n:go[x]{pitch=3 as=me until=me}").unwrap();
    assert_eq!(timed(&store, n)[0].errors, ["pitch until=me: that step begins before it has come"]);
}

#[test]
fn a_link_that_something_lies_across_is_written_as_two_to_the_same_step() {
    let (mut store, n) = page_and_text("::view{show=springs}\n\nThe :go[ball rolls]{pitch=3} on").unwrap();
    let (b, mut c) = narrative::blocks(store.tree(), n)[1].clone();
    let step = c.marks[0].target.clone().unwrap();
    c.marks.push(narrative::Mark { kind: "strong".into(), start: 0, end: 8, ..Default::default() });
    let ops = narrative::plan(store.tree(), n, &[Edit::Set { id: b.to_string(), block: c }], &[], Default::default()).unwrap().ops;
    store.apply(tx("bold", ops)).unwrap();
    let md = narrative::to_markdown(store.tree(), n, line::Form::Edit);
    assert!(md.contains(&format!("**The :go[ball]{{{step} pitch=3}}**:go[ rolls]{{{step}}} on")), "{md}");
    let again = page_and_text(&narrative::to_markdown(store.tree(), n, line::Form::Export)).unwrap();
    assert_eq!((says(&again.0, again.1), narrative::blocks(again.0.tree(), again.1)[1].1.links().len()), (vec!["pitch 3".to_owned()], 2));
    assert!(page_and_text("::view{show=springs}\n\nx :go[]{pitch=3}").err().unwrap().contains("has words"));
}

#[test]
fn a_reader_stays_in_their_step_wherever_the_line_has_it() {
    use reading::How;
    let text = "::view{show=springs}\n\n:go[One.]{pitch=3}\n\n:go[Two.]{pitch=7}\n\n:go[Three.]{pitch=11}";
    let (mut store, n) = page_and_text(text).unwrap();
    let blocks: Vec<NodeId> = narrative::blocks(store.tree(), n).into_iter().map(|(b, _)| b).collect();
    let steps: Vec<NodeId> = line::story(store.tree(), n).steps.iter().map(|s| s.id).collect();
    store.go_to(n, 1, How::At(1.)).unwrap();
    // The words go elsewhere: nothing happens. The step does, and the reader with it.
    let ops = narrative::plan(store.tree(), n, &[Edit::Move { id: blocks[2].to_string(), after: Some(blocks[0].to_string()) }], &[], Default::default()).unwrap().ops;
    store.apply(tx("words", ops)).unwrap();
    assert_eq!((store.read_place(n), pitch(&store)), (Some((1, 1.)), 7.));
    let order = OrderKey::between(store.tree().order_of(steps[0]), store.tree().order_of(steps[1])).unwrap();
    store.apply(tx("step", vec![Op::Reorder { id: steps[2], order }])).unwrap();
    assert_eq!((store.read_place(n), pitch(&store)), (Some((0, 1.)), 7.));
    store.undo(0).unwrap().unwrap();
    assert_eq!((store.read_place(n), pitch(&store)), (Some((1, 1.)), 7.));
    store.undo(0).unwrap().unwrap();
    // The step goes: they stand at the end of the one before. When it is back, so are they.
    edit(&mut store, &format!(r#"<edit><delete id="{}"/></edit>"#, steps[2]));
    assert_eq!((store.read_place(n), pitch(&store)), (Some((0, 1.)), 3.));
    store.undo(0).unwrap().unwrap();
    assert_eq!((store.read_place(n), pitch(&store)), (Some((1, 1.)), 7.));
    // A step is written between where the reader is and where they are on the way to: it goes on from there.
    store.go_to(n, 0, How::At(1.)).unwrap();
    store.go_to(n, 2, How::On).unwrap();
    store.advance(1.);
    store.advance(1.2);
    let before = pitch(&store);
    edit(&mut store, &format!(r#"<edit><write narrative="{n}" after="{}">:go[Between.]{{gap=9}}</write></edit>"#, blocks[2]));
    assert_eq!(pitch(&store), before);
    store.advance(1.201);
    store.advance(1.21);
    assert!((pitch(&store) - before).abs() < 0.5, "{before} {}", pitch(&store));
    store.advance(3.);
    assert_eq!((pitch(&store), store.read_place(n)), (11., Some((3, 1.))));
}

#[test]
fn a_page_s_time_is_taken_from_where_someone_put_it() {
    use reading::How;
    let (mut store, n) = page_and_text("::view{show=springs}\n\n:go[One.]{time=1}\n\n:go[Two.]{time=4}\n\n:go[Three.]{slow=4}").unwrap();
    let page = store.tree().roots_named("springs")[0];
    store.go_to(n, 0, How::At(1.)).unwrap();
    store.set_playhead(page, 2.);
    let mut t = |far| { store.go_to(n, 1, How::At(far)).unwrap(); store.playhead(page) };
    assert_eq!((t(0.), t(0.5)), (2., 3.));
    assert_eq!(store.go_to(n, 1, How::Play).unwrap().1, 2., "as long as it takes from there");
    let mut t = |far| { store.go_to(n, 1, How::At(far)).unwrap(); store.playhead(page) };
    assert_eq!((t(1.), t(0.5)), (4., 2.5), "once the step has taken it, it is the text's again");
    store.stop_reading();
    assert_eq!(store.playhead(page), 0.);
}

#[test]
fn a_text_that_is_read_out_and_written_again_says_the_same() {
    use reading::How;
    // Two steps with the same words, one in the other.
    let text = "::view{show=springs}\n\n:go[:go[One]{pitch=3}]{pitch=4}";
    let (mut store, n) = page_and_text(text).unwrap();
    let mut end = |s: &mut Store| { s.go_to(n, 0, How::At(1.)).unwrap(); pitch(s) };
    let md = narrative::to_markdown(store.tree(), n, line::Form::Export);
    assert_eq!(md.trim_end(), text);
    assert_eq!(end(&mut store), 3.);
    let again = page_and_text(&md).unwrap().0;
    assert_eq!(narrative::to_markdown(again.tree(), n, line::Form::Export), md);
    // A param that is called as a word of the braces is.
    let id = id_of(&store, "pitch");
    edit(&mut store, &format!(r#"<edit><set id="{id}" name="time"/></edit>"#));
    let md = narrative::to_markdown(store.tree(), n, line::Form::Export);
    assert!(md.contains(&format!("{{{id}=")), "{md}");
    // The words of a step are around code, whatever comes first in the block.
    let mark = |kind: &str| narrative::Mark { kind: kind.into(), start: 0, end: 1, ..Default::default() };
    assert_eq!(narrative::inline_markdown("x", &[mark("code"), mark("go")], &[]), ":go[`x`]{}");
}

#[test]
fn a_step_shows_what_the_one_around_it_is_about_and_goes_to_numbers_only() {
    let (store, n) = page_and_text("::view{show=springs}\n\n:go[First :go[one]{gap=1} and :go[two]{gap=2 focus=ruler}.]{focus=bar}").unwrap();
    let focus: Vec<_> = timed(&store, n).into_iter().map(|s| s.focus).collect();
    assert_eq!(focus, [id_of(&store, "bar").to_string(), id_of(&store, "ruler").to_string()]);
    let id = id_of(&store, "bar");
    for (text, why) in [
        (":go[x]{slow=inf}".to_owned(), "is no number to go to"),
        (":go[x]{pitch=NaN}".into(), "is no number to go to"),
        (":go[x]{bar.fill=red}".into(), "a step sets a colour as #rrggbb"),
        (format!(":val{{{id}.no.such}}"), "no facet"),
        (format!(":go[x]{{focus={id}.no.such}}"), "is gone, or no id"),
    ] {
        let e = page_and_text(&format!("::view{{show=springs}}\n\n{text}")).err().unwrap_or_else(|| panic!("{text} was taken"));
        assert!(e.contains(why), "{text}: {e}");
    }
    assert!(page_and_text("::view{show=springs}\n\n:go[x]{word=\"@home\"} :val{angle.accumulate.value}").is_ok());
}
