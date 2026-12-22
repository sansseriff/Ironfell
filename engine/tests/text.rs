use iron_document::{Actor, NodeId, Store, TransactionInput};
use kurbo::{Affine, Point};
struct View {
    rect: [u32; 4],
    transform: Affine,
}
mod tools {
    #[derive(Default)]
    pub struct Overlay {
        pub outline: kurbo::BezPath,
        pub highlight: kurbo::BezPath,
        pub caret: Option<kurbo::Line>,
    }
}
#[allow(dead_code)]
#[path = "../text.rs"]
mod text;
use text::{End, TextEdit};

fn scene(body: &str) -> (Store, std::collections::BTreeMap<String, NodeId>) {
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        &format!(r#"<edit><composition id="$page" name="page" dims="2d">{body}</composition></edit>"#),
        None,
    )
    .unwrap_or_else(|f| panic!("{}", f.message()));
    let ids = plan.aliases.into_iter().collect();
    doc.apply(TransactionInput {
        label: "scene".into(),
        actor: Actor::Human,
        ts: 0,
        exact: false,
        idempotency_key: None,
        ops: plan.ops,
    })
    .unwrap();
    (doc, ids)
}
fn content(doc: &Store, id: NodeId) -> String {
    iron_document::text::content(doc, id)
}
fn begin(doc: &mut Store, id: NodeId, at: Option<Point>) -> TextEdit {
    TextEdit::begin(doc, "p".into(), id, Affine::IDENTITY, at, None).expect("editable")
}
const VIEW: View = View {
    rect: [100, 50, 800, 600],
    transform: Affine::scale(2.),
};

#[test]
fn typing_previews_then_commits_once() {
    let (mut doc, ids) = scene(r#"<text id="$t" x="10" y="20" content="one two" font.size="20"/>"#);
    let t = ids["$t"];
    let version = doc.authored().version();
    let mut e = begin(&mut doc, t, None);
    let sent = e.event(&doc, &VIEW);
    assert_eq!((sent["anchor"].as_u64(), sent["focus"].as_u64()), (Some(0), Some(7)));
    for (i, s) in ["n", "né", "né😀"].iter().enumerate() {
        let end = s.encode_utf16().count() as u32;
        assert!(!e.replace(&mut doc, (*s).into(), end, end, i as u32 + 1));
        assert_eq!(content(&doc, t), *s);
    }
    assert_eq!(doc.authored().version(), version, "typing wrote to the document");
    let sent = e.event(&doc, &VIEW);
    assert_eq!((sent["focus"].as_u64(), sent["seq"].as_u64()), (Some(4), Some(3)));
    // Panel origin plus twice the page position.
    assert!(sent["caret"][0].as_f64().unwrap() > 120. && sent["caret"][1].as_f64().unwrap() >= 90.);
    assert!(e.overlay(&doc, &VIEW).caret.is_some());
    assert!(matches!(e.finish(&mut doc, false, 1), End::Kept));
    assert_eq!(content(&doc, t), "né😀");
    doc.undo(2).unwrap().unwrap();
    assert_eq!(content(&doc, t), "one two");
}

#[test]
fn an_unchanged_or_cancelled_edit_leaves_no_history() {
    let (mut doc, ids) = scene(r#"<text id="$t" content="same"/>"#);
    let version = doc.authored().version();
    let e = begin(&mut doc, ids["$t"], None);
    e.finish(&mut doc, false, 1);
    let mut e = begin(&mut doc, ids["$t"], None);
    e.replace(&mut doc, "other".into(), 5, 5, 1);
    e.finish(&mut doc, true, 2);
    assert_eq!((doc.authored().version(), content(&doc, ids["$t"])), (version, "same".into()));
    assert!(doc.active_gesture().is_none());
}

#[test]
fn a_press_places_the_caret_and_a_double_press_takes_the_word() {
    let (mut doc, ids) = scene(r#"<text id="$t" x="10" y="20" content="one two" font.size="20"/>"#);
    let t = ids["$t"];
    let frame = iron_document::text::measure(&doc, t).frame;
    let last = Point::new(10. + frame.x1 - 4., 20. + frame.center().y);
    let mut e = begin(&mut doc, t, Some(last));
    let range = |e: &TextEdit, doc: &Store| {
        let s = e.event(doc, &VIEW);
        (s["anchor"].as_u64().unwrap(), s["focus"].as_u64().unwrap())
    };
    assert_eq!(range(&e, &doc), (4, 7));
    assert!(!e.overlay(&doc, &VIEW).highlight.elements().is_empty());
    e.press(&doc, Point::new(10.5, 30.), false, false);
    assert_eq!(range(&e, &doc), (0, 0));
    e.press(&doc, last + (20., 0.), false, true);
    assert_eq!(range(&e, &doc), (0, 7));
    assert!(e.contains(&doc, last) && !e.contains(&doc, Point::new(9., 30.)));
}

#[test]
fn styles_follow_the_characters_and_commit_with_them() {
    let (mut doc, ids) = scene(r#"<text id="$t" content="one two"/>"#);
    let t = ids["$t"];
    let mut e = begin(&mut doc, t, None);
    e.replace(&mut doc, "one two".into(), 4, 7, 1);
    e.toggle(&mut doc, "bold");
    e.replace(&mut doc, "a one two".into(), 1, 1, 2);
    e.finish(&mut doc, false, 1);
    let runs = iron_document::text::runs(&doc, t);
    assert_eq!((runs.len(), runs[0].start, runs[0].end, runs[0].style.weight), (1, 6, 9, Some(700.)));
    // On again turns it off.
    let mut e = begin(&mut doc, t, None);
    e.replace(&mut doc, "a one two".into(), 6, 9, 1);
    e.toggle(&mut doc, "bold");
    assert_eq!(iron_document::text::runs(&doc, t)[0].style.weight, Some(400.));
}

#[test]
fn typing_over_bound_words_sets_their_source() {
    let (mut doc, ids) = scene(
        r#"<text id="$a" content="name"/><text id="$b" y="40" content="{= $a.text.content}"/>
           <text id="$c" y="80" content="{= $a.text.content + '!' + $a.text.content}"/>"#,
    );
    let (a, b) = (ids["$a"], ids["$b"]);
    assert!(!text::editable(&doc, ids["$c"]), "words that cannot be inverted");
    if text::editable(&doc, b) {
        let mut e = begin(&mut doc, b, None);
        e.replace(&mut doc, "new".into(), 3, 3, 1);
        assert!(matches!(e.finish(&mut doc, false, 1), End::Kept));
        assert_eq!((content(&doc, a), content(&doc, b)), ("new".into(), "new".into()));
        assert!(doc.tree().leaf(b, "text.content".parse().unwrap()).unwrap().expr().is_some());
    }
}

#[test]
fn a_new_text_is_one_step_and_goes_when_left_empty() {
    use iron_document::{LeafStruct, Op, OrderKey, TypeId, facet};
    let (mut doc, ids) = scene("");
    let page = ids["$page"];
    let make = |doc: &mut Store| {
        let id = doc.tree().next_ids(1)[0];
        doc.apply(TransactionInput {
            label: "add text".into(),
            actor: Actor::Human,
            ts: 0,
            exact: false,
            idempotency_key: None,
            ops: vec![Op::Create {
                id,
                ty: TypeId::lookup("text").unwrap(),
                parent: Some(page),
                order: OrderKey::first(),
                facets: vec![
                    facet::Transform2d::default().wrap(),
                    facet::Text::default().wrap(),
                    facet::Font::default().wrap(),
                ],
            }],
        })
        .unwrap();
        let version = doc.authored().version();
        (id, TextEdit::begin(doc, "p".into(), id, Affine::IDENTITY, None, Some(version)).unwrap())
    };
    let (id, e) = make(&mut doc);
    assert!(matches!(e.finish(&mut doc, false, 1), End::Removed));
    assert!(!doc.tree().is_live(id) && doc.tree().children(page).is_empty());
    let (id, mut e) = make(&mut doc);
    e.replace(&mut doc, "Label".into(), 5, 5, 1);
    e.finish(&mut doc, false, 2);
    assert_eq!(content(&doc, id), "Label");
    doc.undo(3).unwrap().unwrap();
    assert!(!doc.tree().is_live(id), "typing a label took two undos");
}

#[test]
fn utf16_round_trips() {
    let s = "aé😀b";
    for (byte, unit) in [(0, 0), (1, 1), (3, 2), (7, 4), (8, 5)] {
        assert_eq!((text::utf16_of(s, byte), text::byte_of(s, unit)), (unit, byte));
    }
}
