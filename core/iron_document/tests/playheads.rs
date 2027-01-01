//! Each page's own playhead (`EN-20`): clips live in their page's timeline
//! and play at that page's time; a hidden page's playhead holds; an entity
//! is keyed from one page only (the stopgap until runs exist).

use iron_document::*;

fn edit(store: &mut Store, xml: &str) -> Result<(), String> {
    let (tx, _) = iron_document::edit::transaction(store, xml, "test", Actor::Human)?;
    store.apply(tx).map(|_| ()).map_err(|e| e.iter().map(|x| x.message.clone()).collect::<Vec<_>>().join("; "))
}

fn named(store: &Store, name: &str) -> NodeId {
    let v = store.view(&ViewQuery { connections: Vec::new(), relation: ViewRelation::Tree, scope: None, fidelity: Fidelity::Full, depth: None, expand: vec![], omit_defaults: false }).unwrap();
    let at = v.find(&format!("name=\"{name}\"")).unwrap_or_else(|| panic!("no {name} in {v}"));
    let open = v[..at].rfind('<').unwrap();
    v[open..at][v[open..at].find("id=\"").unwrap() + 4..].split('"').next().unwrap().parse().unwrap()
}

fn x(store: &Store, id: NodeId) -> f64 {
    store.resolved(id, "transform2d.x".parse().unwrap()).and_then(|v| v.as_f64()).unwrap()
}

/// Two pages, each a rect slid from 0 to 100 over 2 s by a clip given
/// `in=` the page (made in the same edit: it goes in the page's timeline).
fn two_pages() -> Store {
    let mut store = Store::new();
    edit(
        &mut store,
        r#"<edit>
          <composition id="$a" name="A" dims="2d"><rect id="$ra" name="ra" w="10" h="10"/></composition>
          <composition id="$b" name="B" dims="2d"><rect id="$rb" name="rb" w="10" h="10"/></composition>
          <clip in="$a" id="$ca" name="ca" start="0" prop="transform2d.x"><key t="0" value="0" easing="linear"/><key t="2" value="100"/></clip>
          <clip in="$b" id="$cb" name="cb" start="0" prop="transform2d.x"><key t="0" value="0" easing="linear"/><key t="2" value="100"/></clip>
          <link from="$ca" to="$ra" rel="animates"/>
          <link from="$cb" to="$rb" rel="animates"/>
        </edit>"#,
    )
    .unwrap();
    store
}

#[test]
fn a_clip_goes_in_its_page_s_timeline_and_plays_at_its_page_s_playhead() {
    let mut store = two_pages();
    let (a, b, ra, rb, ca) = (named(&store, "A"), named(&store, "B"), named(&store, "ra"), named(&store, "rb"), named(&store, "ca"));
    let doc = store.tree();
    let tl = doc.live(ca).unwrap().parent.unwrap();
    assert_eq!(doc.live(tl).unwrap().ty.name(), "timeline");
    assert_eq!(doc.live(tl).unwrap().parent, Some(a), "the clip is in A's own timeline");
    assert_eq!(time::home(doc, ca), Some(a));
    store.set_playhead(a, 1.0);
    store.set_playhead(b, 2.0);
    assert_eq!((store.playhead(a), store.playhead(b)), (1.0, 2.0));
    assert!((x(&store, ra) - 50.0).abs() < 1e-9, "A at 1 s");
    assert!((x(&store, rb) - 100.0).abs() < 1e-9, "B at 2 s");
    // Moving one leaves the other where it is.
    store.set_playhead(a, 0.5);
    assert!((x(&store, ra) - 25.0).abs() < 1e-9);
    assert!((x(&store, rb) - 100.0).abs() < 1e-9);
    // The index gives each page its own time.
    let (index, _) = store.index_view(&[]);
    assert!(index.contains(&format!("id=\"{a}\" name=\"A\" children=\"2\" time=\"0.5s\"")), "{index}");
}

#[test]
fn a_hidden_page_s_playhead_holds_and_its_clips_resume_where_they_left_off() {
    let mut store = two_pages();
    let (a, b, ra) = (named(&store, "A"), named(&store, "B"), named(&store, "ra"));
    store.set_observe_all(false);
    let seen = store.observe(Interest::Region { composition: a, rect: [-1000., -1000., 2000., 2000.], zoom: 1. });
    let _b = store.observe(Interest::Region { composition: b, rect: [-1000., -1000., 2000., 2000.], zoom: 1. });
    for p in [a, b] {
        let clock = store.ensure_clock(p).unwrap();
        store.apply_session(vec![Op::Set { id: clock, path: "clock.playing".parse().unwrap(), slot: Slot::Const(Value::Bool(true)) }]).unwrap();
    }
    store.advance(0.0);
    store.advance(0.5);
    assert!((store.playhead(a) - 0.5).abs() < 1e-9 && (store.playhead(b) - 0.5).abs() < 1e-9, "both play while shown");
    let (index, _) = store.index_view(&[]);
    assert!(index.contains("time=\"0.5s\" playing=\"yes\""), "the index says it plays: {index}");
    // A hidden: its playhead holds while B's runs on.
    store.unobserve(seen);
    store.advance(1.0);
    store.advance(1.5);
    assert!((store.playhead(a) - 0.5).abs() < 1e-9, "A held at {}", store.playhead(a));
    assert!((store.playhead(b) - 1.5).abs() < 1e-9, "B ran on to {}", store.playhead(b));
    assert!((x(&store, ra) - 25.0).abs() < 1e-9, "A's rect where A left off");
    // Shown again, A resumes from 0.5, not from where B got to: the frame
    // it is shown in (0.1 s) and the next (0.2 s).
    let _a = store.observe(Interest::Region { composition: a, rect: [-1000., -1000., 2000., 2000.], zoom: 1. });
    store.advance(1.6);
    store.advance(1.8);
    assert!((store.playhead(a) - 0.8).abs() < 1e-6, "A resumed: {}", store.playhead(a));
}

#[test]
fn an_entity_is_keyed_from_one_page_only() {
    let mut store = Store::new();
    edit(
        &mut store,
        r##"<edit>
          <let id="$v" name="level" value="0"/>
          <composition id="$a" name="A" dims="2d"/>
          <composition id="$b" name="B" dims="2d"/>
          <clip in="$a" id="$ca" name="ca" start="0" prop="let.value"><key t="0" value="0"/><key t="1" value="1"/></clip>
          <link from="$ca" to="$v" rel="animates"/>
        </edit>"##,
    )
    .unwrap();
    let (b, v) = (named(&store, "B"), named(&store, "level"));
    // A second clip on the same page is fine; one on another page is not.
    let refused = edit(
        &mut store,
        &format!(r#"<edit><clip in="{b}" id="$cb" name="cb" start="0" prop="let.value"><key t="0" value="2"/><key t="1" value="3"/></clip><link from="$cb" to="{v}" rel="animates"/></edit>"#),
    )
    .unwrap_err();
    assert!(refused.contains("already animated on page A"), "{refused}");
}

#[test]
fn a_timeline_and_a_clip_have_their_places() {
    let mut store = Store::new();
    let root = edit(&mut store, r#"<edit><timeline name="loose"/></edit>"#).unwrap_err();
    assert!(root.contains("timeline"), "{root}");
    edit(&mut store, r#"<edit><composition id="$a" name="A" dims="2d"><group id="$g" name="g"/></composition></edit>"#).unwrap();
    let g = named(&store, "g");
    let inside = edit(&mut store, &format!(r#"<edit><timeline in="{g}" name="t"/></edit>"#)).unwrap_err();
    assert!(inside.contains("a timeline goes directly in a page"), "{inside}");
}

#[test]
fn of_two_clips_on_a_leaf_the_one_that_began_last_has_it() {
    let mut store = two_pages();
    let (a, ra) = (named(&store, "A"), named(&store, "ra"));
    // The later one in time is made first, so it has the lower id.
    edit(
        &mut store,
        &format!(r#"<edit><clip in="{a}" id="$late" name="late" start="6" prop="transform2d.x"><key t="0" value="50"/><key t="1" value="60"/></clip><link from="$late" to="{ra}" rel="animates"/></edit>"#),
    )
    .unwrap();
    edit(
        &mut store,
        &format!(r#"<edit><clip in="{a}" id="$mid" name="mid" start="3" prop="transform2d.x"><key t="0" value="100"/><key t="1" value="50"/></clip><link from="$mid" to="{ra}" rel="animates"/></edit>"#),
    )
    .unwrap();
    store.set_playhead(a, 7.0);
    assert!((x(&store, ra) - 60.0).abs() < 1e-9, "the one that began last");
    store.set_playhead(a, 5.0);
    assert!((x(&store, ra) - 50.0).abs() < 1e-9, "the one before it holds until it begins");
}

/// What happens at the words of a text: each cue begins where the one before it ends, after its pause, so what is made longer moves what comes after it.
#[test]
fn a_cue_begins_where_the_one_before_it_ends() {
    let mut store = two_pages();
    let (a, ra) = (named(&store, "A"), named(&store, "ra"));
    // A first clip makes the timeline.
    edit(&mut store, &format!(r#"<edit><clip in="{a}" id="$c" name="first" start="0" prop="transform2d.y"><key t="0" value="0"/></clip><link from="$c" to="{ra}" rel="animates"/></edit>"#)).unwrap();
    let row = timeline_view::timeline_of(store.tree(), a).unwrap();
    edit(
        &mut store,
        &format!(
            r#"<edit><cue in="{row}" id="$one" name="one" start="1"><clip id="$x" name="go" start="0.5" prop="transform2d.x"><key t="0" value="0"/><key id="$end" name="end" t="2" value="100"/></clip></cue>
            <cue in="{row}" id="$two" name="two" start="0.5"><clip id="$y" name="back" start="0" prop="transform2d.x"><key t="0" value="100"/><key t="1" value="0"/></clip></cue>
            <link from="$x" to="{ra}" rel="animates"/><link from="$y" to="{ra}" rel="animates"/></edit>"#
        ),
    )
    .unwrap();
    let when = |s: &Store| time::cues(s.tree(), row, &Default::default()).iter().map(|c| (c.start, c.end)).collect::<Vec<_>>();
    assert_eq!(when(&store), [(1., 3.5), (4., 5.)]);
    store.set_playhead(a, 2.5);
    assert!((x(&store, ra) - 50.).abs() < 1e-9);
    store.set_playhead(a, 4.5);
    assert!((x(&store, ra) - 50.).abs() < 1e-9);
    // The end of the first is pulled out by a second.
    let end = store.tree().nodes().find(|n| n.is_live() && store.tree().get::<facet::Name>(n.id).and_then(|f| f.text.constant()).and_then(|v| v.as_str()) == Some("end")).unwrap().id;
    edit(&mut store, &format!(r#"<edit><set id="{end}" t="3"/></edit>"#)).unwrap();
    assert_eq!(when(&store), [(1., 4.5), (5., 6.)]);
    assert!((x(&store, ra) - 100.).abs() < 1e-9, "at 4.5 the first has just come to its end");
    store.undo(0).unwrap().unwrap();
    // While it is pulled, and not written yet, the picture goes with it; and back if it is let go of.
    store.set_playhead(a, 2.5);
    store.preview(end, "key.t".parse().unwrap(), Value::Number(4.));
    assert!((x(&store, ra) - 25.).abs() < 1e-9, "{}", x(&store, ra));
    store.unpreview(end, "key.t".parse().unwrap());
    assert!((x(&store, ra) - 50.).abs() < 1e-9);
    store.set_playhead(a, 4.5);
    assert_eq!(when(&store), [(1., 3.5), (4., 5.)]);
    assert!((x(&store, ra) - 50.).abs() < 1e-9);
}

/// By hand, in what a text tells: ◇ makes a movement in the cue that is played there and not in another, a value that is given is where it goes, and ◇ takes it away.
#[test]
fn a_movement_made_by_hand_is_one_of_the_cue_that_is_played() {
    let mut store = two_pages();
    let (a, ra) = (named(&store, "A"), named(&store, "ra"));
    edit(&mut store, &format!(r#"<edit><clip in="{a}" id="$c" name="first" start="0" prop="transform2d.y"><key t="0" value="0"/></clip><link from="$c" to="{ra}" rel="animates"/></edit>"#)).unwrap();
    let row = timeline_view::timeline_of(store.tree(), a).unwrap();
    let clip = |n: &str, from: f64, to: f64| format!(r#"<clip id="${n}" name="{n}" start="0" prop="transform2d.x"><key t="0" value="{from}"/><key t="1" value="{to}"/></clip>"#);
    edit(&mut store, &format!(r#"<edit><cue in="{row}" name="one" start="0">{}</cue><cue in="{row}" name="two" start="1"><clip name="still" id="$s" start="0" prop="transform2d.y"><key t="0" value="0"/><key t="2" value="0"/></clip></cue><cue in="{row}" name="three" start="1">{}</cue>
        <link from="$x1" to="{ra}" rel="animates"/><link from="$s" to="{ra}" rel="animates"/><link from="$x3" to="{ra}" rel="animates"/></edit>"#, clip("x1", 0., 10.), clip("x3", 10., 20.))).unwrap();
    let when = |s: &Store| time::cues(s.tree(), row, &Default::default()).iter().map(|c| (c.start, c.end)).collect::<Vec<_>>();
    let was = when(&store);
    assert_eq!(was, [(0., 1.), (2., 4.), (5., 6.)]);
    let leaf = Leaf { node: ra, path: "transform2d.x".parse().unwrap() };
    let apply = |s: &mut Store, ops: Vec<Op>| { s.apply(TransactionInput { label: "t".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false }).unwrap(); timeline_view::go_to_its_end(s, &ops); };
    // In the second, where x rests.
    store.set_playhead(a, 2.5);
    let ops = timeline_view::key_leaf_ops(&store, leaf).unwrap();
    apply(&mut store, ops);
    assert_eq!((when(&store), store.playhead(a), x(&store, ra)), (was.clone(), 3., 10.), "nothing of the others moves, and one stands at its end");
    let ops = timeline_view::set_animated_ops(&store, leaf, Value::Number(50.)).unwrap();
    apply(&mut store, ops);
    assert_eq!(x(&store, ra), 50.);
    store.set_playhead(a, 2.75);
    assert!((x(&store, ra) - 30.).abs() < 1e-9);
    // Away again with the diamond at either end.
    store.set_playhead(a, 2.5);
    let ops = timeline_view::key_leaf_ops(&store, leaf).unwrap();
    apply(&mut store, ops);
    store.set_playhead(a, 3.);
    assert_eq!((when(&store), x(&store, ra)), (was, 10.));
    // A value alone makes one too.
    let ops = timeline_view::set_animated_ops(&store, leaf, Value::Number(70.)).unwrap();
    apply(&mut store, ops);
    assert_eq!((store.playhead(a), x(&store, ra)), (3.5, 70.));
}
