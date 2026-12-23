#[allow(dead_code)]
#[path = "../../core/answers.rs"]
mod answers;

use iron_document::Value;
use serde_json::json;
use std::sync::Arc;

#[test]
fn shared_columns_retain_the_previous_publication_across_recolor() {
    let mut payload = json!({
        "scene": [{"geometry":{"positions":{"__ironColumn":0}, "colors":{"__ironColumn":1}}}],
        "data": {"sleeve":{"positions":{"__ironColumn":0},"indices":{"__ironColumn":2}}},
        "__ironColumns": {"xy":0,"streams":[[3,false],[4,false],[3,true]]}
    });
    let mut stream = [1.,2.,3., 1.,0.,0.,1., f32::from_bits(2),f32::from_bits(1),0.];
    let read = |p: &Value| p.field("data").unwrap().field("sleeve").unwrap().field("positions").unwrap().as_series().unwrap().0.clone();
    let first = answers::unpack_columns(&mut payload.clone(), &stream, None).unwrap();
    let Value::List(rows) = first.field("scene").unwrap() else { panic!() };
    let positions = rows[0].field("geometry").unwrap().field("positions").unwrap().as_series().unwrap().0;
    assert!(Arc::ptr_eq(positions, &read(&first)));
    assert_eq!(first.field("data").unwrap().field("sleeve").unwrap().field("indices").unwrap().as_series().unwrap().0.as_ref(), [2.,1.,0.]);
    stream[4] = 1.;
    let second = answers::unpack_columns(&mut payload.clone(), &stream, Some(&first)).unwrap();
    assert_ne!(first, second);
    assert!(Arc::ptr_eq(&read(&first), &read(&second)));
    assert!(answers::unpack_columns(&mut payload.clone(), &stream[1..], None).is_err());
    stream[0] = f32::INFINITY;
    assert!(answers::unpack_columns(&mut payload, &stream, None).is_err());
}
