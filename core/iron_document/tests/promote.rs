//! Promotion (`EN-22`, plans/notes/promotion-to-behaviour.md): clips on one
//! instance's parts become its component's behaviour, and the page plays
//! the same.

use iron_document::*;

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn edit(store: &mut Store, xml: &str) -> Result<String, String> {
    let plan = edit::plan(store, &format!("<edit>{xml}</edit>"), None).map_err(|f| f.message())?;
    let summary = plan.summary.join("\n");
    store.apply(tx("edit", plan.ops)).map_err(|e| format!("{e:?}"))?;
    Ok(summary)
}

fn attr(summary: &str, tag: &str, k: &str) -> NodeId {
    let line = summary.lines().find(|l| l.contains(&format!("<{tag}"))).unwrap_or_else(|| panic!("no <{tag}> in {summary}"));
    let start = line.find(&format!(" {k}=\"")).unwrap() + k.len() + 3;
    line[start..start + line[start..].find('"').unwrap()].parse().unwrap()
}

struct Lamp {
    store: Store,
    page: NodeId,
    entity: NodeId,
    glow: NodeId,
    /// The picture's copy of the glow and of the label.
    glow_copy: NodeId,
    label_copy: NodeId,
}

/// `lamp`: a glow rect and a label; one instance on page A.
fn lamp() -> Lamp {
    let mut store = Store::new();
    let s = edit(
        &mut store,
        r##"<library id="$lib"><definition id="$d" name="lamp"><template notation="free">
              <rect id="$glow" name="glow" w="40" h="40" opacity="0.2" fill.color="#333333"/>
              <text id="$label" name="label" y="50" content="off"/>
            </template></definition></library>
            <composition id="$a" name="A" dims="2d"/>
            <place def="$d" in="$a" x="0" y="0" id="$e" name="L1"/>"##,
    )
    .unwrap();
    let doc = store.tree();
    let page = *doc.roots().iter().find(|&&r| doc.get::<facet::Name>(r).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some("A")).unwrap();
    let (entity, u) = (attr(&s, "placed", "entity"), attr(&s, "placed", "use"));
    let def = attr(&s, "placed", "definition");
    let template = doc.children(def).iter().copied().find(|&c| doc.live(c).unwrap().ty.name() == "template").unwrap();
    let [glow, label] = doc.children(template)[..] else { panic!() };
    Lamp { store, page, entity, glow, glow_copy: NodeId::expanded(u, glow).unwrap(), label_copy: NodeId::expanded(u, label).unwrap() }
}

impl Lamp {
    /// Clips on page A: the glow's opacity 0.2 → 1 over 1–3 s (Easy Ease),
    /// its x 0 → 100 over 1–2 s, the label off → on at 2.5 s.
    fn clips(&mut self) -> Vec<NodeId> {
        let (a, g, l) = (self.page, self.glow_copy, self.label_copy);
        let s = edit(
            &mut self.store,
            &format!(
                r#"<clip in="{a}" id="$o" name="glow up" start="0" prop="appearance.opacity"><key t="1" value="0.2" easing="easy_ease"/><key t="3" value="1"/></clip>
                   <clip in="{a}" id="$x" name="slide" start="0" prop="transform2d.x"><key t="1" value="0" easing="linear"/><key t="2" value="100"/></clip>
                   <clip in="{a}" id="$t" name="say on" start="0" prop="text.content"><key t="1" value="off" easing="hold"/><key t="2.5" value="on"/></clip>
                   <link from="$o" to="{g}" rel="animates"/><link from="$x" to="{g}" rel="animates"/><link from="$t" to="{l}" rel="animates"/>"#
            ),
        )
        .unwrap();
        let _ = s;
        let doc = self.store.tree();
        let tl = doc.children(a).iter().copied().find(|&c| doc.live(c).unwrap().ty.name() == "timeline").unwrap();
        doc.children(tl).to_vec()
    }

    /// What the picture shows at page time `t`: opacity, x, words.
    fn at(&mut self, t: f64, now: &mut f64) -> (f64, f64, String) {
        self.store.set_playhead(self.page, t);
        *now += 1.0;
        self.store.advance_machines(*now);
        let r = |n: NodeId, p: &str| self.store.resolved(n, p.parse().unwrap()).unwrap();
        (r(self.glow_copy, "appearance.opacity").as_f64().unwrap(), r(self.glow_copy, "transform2d.x").as_f64().unwrap(), r(self.label_copy, "text.content").as_str().unwrap().to_owned())
    }
}

const TIMES: [f64; 9] = [1.0, 1.25, 1.5, 2.0, 2.25, 2.5, 2.75, 3.0, 3.5];

#[test]
fn a_promoted_clip_plays_the_same_forwards_and_backwards_and_undoes_in_one_step() {
    let mut l = lamp();
    let clips = l.clips();
    let mut now = 0.0;
    let before: Vec<_> = TIMES.iter().map(|&t| l.at(t, &mut now)).collect();
    let ids = clips.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    let s = edit(&mut l.store, &format!(r#"<promote entity="{}" clips="{ids}" machine="power" states="off on"/>"#, l.entity)).unwrap();
    let doc = l.store.tree();
    for c in &clips {
        assert!(!doc.is_live(*c), "the clip went");
    }
    assert!(l.store.tree().leaf(l.glow, "appearance.opacity".parse().unwrap()).unwrap().expr().is_some(), "the glow reads a channel");
    let promoted = attr(&s, "promoted", "machine");
    assert_eq!(machine::state_names(l.store.tree(), promoted), vec!["off", "on"]);
    // Forwards, then backwards: the same picture at every time.
    for (i, &t) in TIMES.iter().enumerate() {
        let got = l.at(t, &mut now);
        let want = &before[i];
        assert!((got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9 && got.2 == want.2, "at {t}s: {got:?}, before {want:?}");
    }
    for (i, &t) in TIMES.iter().enumerate().rev() {
        let got = l.at(t, &mut now);
        assert!((got.0 - before[i].0).abs() < 1e-9 && (got.1 - before[i].1).abs() < 1e-9 && got.2 == before[i].2, "back at {t}s: {got:?}");
    }
    // One step back.
    l.store.undo(0).unwrap().unwrap();
    assert!(clips.iter().all(|c| l.store.tree().is_live(*c)), "the clips are back");
    assert!(machine::machines(l.store.tree(), attr(&s, "promoted", "definition")).is_empty(), "and the machine gone");
    for (i, &t) in TIMES.iter().enumerate() {
        assert_eq!(l.at(t, &mut now), before[i]);
    }
}

#[test]
fn a_key_inside_a_leg_asks_for_a_stop_and_a_stop_there_makes_three_states() {
    let mut l = lamp();
    let (a, g) = (l.page, l.glow_copy);
    edit(&mut l.store, &format!(r#"<clip in="{a}" id="$x" name="there and back" start="0" prop="transform2d.x"><key t="1" value="0" easing="linear"/><key t="2" value="100" easing="linear"/><key t="3" value="0"/></clip><link from="$x" to="{g}" rel="animates"/>"#)).unwrap();
    let doc = l.store.tree();
    let tl = doc.children(a).iter().copied().find(|&c| doc.live(c).unwrap().ty.name() == "timeline").unwrap();
    let clip = doc.children(tl)[0];
    let refused = edit(&mut l.store, &format!(r#"<promote entity="{}" clips="{clip}" machine="bounce"/>"#, l.entity)).unwrap_err();
    assert!(refused.contains("has a key at 2s between start and end: add a stop there"), "{refused}");
    let mut now = 0.0;
    let before: Vec<_> = [1.0, 1.5, 2.0, 2.5, 3.0].iter().map(|&t| l.at(t, &mut now)).collect();
    let s = edit(&mut l.store, &format!(r#"<promote entity="{}" clips="{clip}" machine="bounce" at="1 2 3"/>"#, l.entity)).unwrap();
    assert_eq!(machine::state_names(l.store.tree(), attr(&s, "promoted", "machine")), vec!["stop_1", "stop_2", "stop_3"]);
    for (i, &t) in [1.0, 1.5, 2.0, 2.5, 3.0].iter().enumerate() {
        assert_eq!(l.at(t, &mut now), before[i], "at {t}s");
    }
}

#[test]
fn a_promotion_that_would_stop_other_clips_is_refused() {
    let mut l = lamp();
    let clips = l.clips();
    // A second instance on page B, its glow faded by B's own clip.
    let def = attr_def(&l);
    let s = edit(&mut l.store, &format!(r#"<composition id="$b" name="B" dims="2d"/><place def="{def}" in="$b" x="0" y="0" name="L2"/>"#)).unwrap();
    let u2 = attr(&s, "placed", "use");
    let b = l.store.tree().live(u2).unwrap().parent.unwrap();
    edit(&mut l.store, &format!(r#"<clip in="{b}" id="$f" name="fade" start="0" prop="appearance.opacity"><key t="0" value="1"/><key t="1" value="0"/></clip><link from="$f" to="{}" rel="animates"/>"#, NodeId::expanded(u2, l.glow).unwrap())).unwrap();
    let ids = clips.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    let refused = edit(&mut l.store, &format!(r#"<promote entity="{}" clips="{ids}" machine="power"/>"#, l.entity)).unwrap_err();
    assert!(refused.contains("would stop other clips playing: fade (glow.appearance.opacity on page B)"), "{refused}");
    // Without the opacity, the rest goes, and L2 is named as changing (it
    // starts in the first state's look).
    let rest = clips.iter().filter(|&&c| l.store.tree().get::<facet::Clip>(c).and_then(|x| x.prop.constant()).and_then(|v| v.as_str()) != Some("appearance.opacity")).map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    let s = edit(&mut l.store, &format!(r#"<promote entity="{}" clips="{rest}" machine="power"/>"#, l.entity)).unwrap();
    assert!(!s.contains("changes="), "the first state looks as the drawing does: {s}");
}

fn attr_def(l: &Lamp) -> NodeId {
    expand::linked_definition(l.store.tree(), l.entity).unwrap()
}

#[test]
fn a_promoted_value_can_become_an_input() {
    let mut l = lamp();
    let clips = l.clips();
    let opacity = clips.iter().copied().find(|&c| l.store.tree().get::<facet::Clip>(c).and_then(|x| x.prop.constant()).and_then(|v| v.as_str()) == Some("appearance.opacity")).unwrap();
    let ids = clips.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    edit(&mut l.store, &format!(r#"<promote entity="{}" clips="{ids}" machine="power" states="off on" inputs="{opacity}"/>"#, l.entity)).unwrap();
    // The lamp has an input for how bright "on" is; this one asks for 0.6.
    edit(&mut l.store, &format!(r#"<set id="{}" args.glow_opacity="0.6"/>"#, l.entity)).unwrap();
    let mut now = 0.0;
    assert!((l.at(3.5, &mut now).0 - 0.6).abs() < 1e-9, "on, at its own brightness");
    assert!((l.at(1.0, &mut now).0 - 0.2).abs() < 1e-9, "off as before");
}
