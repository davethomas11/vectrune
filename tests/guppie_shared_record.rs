use rune_runtime::apps::guppie::shared_record::SharedRecord;
use serde_json::{json, Value};

#[test]
fn shared_records_preserve_identity_presence_and_rebinding() {
    let first = SharedRecord::from_json(json!({"value": 1, "empty": null})).unwrap();
    let mut slot = Some(first.clone());
    let saved = slot.clone().unwrap();

    assert_eq!(saved.get("missing"), None);
    assert_eq!(saved.get("empty"), Some(Value::Null));
    saved.set("value", json!(2)).unwrap();
    saved.set("added", json!(true)).unwrap();
    assert_eq!(first.get("value"), Some(json!(2)));
    assert_eq!(first.get("added"), Some(json!(true)));

    slot = Some(SharedRecord::from_json(json!({"value": 7})).unwrap());
    slot.as_ref().unwrap().set("value", json!(8)).unwrap();
    assert_eq!(saved.get("value"), Some(json!(2)));
    assert_eq!(slot.as_ref().unwrap().get("value"), Some(json!(8)));
    slot = None;
    assert!(slot.is_none());
    assert_eq!(
        serde_json::to_value(saved).unwrap(),
        json!({
            "value": 2, "empty": null, "added": true
        })
    );
}

#[test]
fn shared_records_reject_non_scalar_values_without_mutating() {
    assert!(SharedRecord::from_json(json!(null)).is_err());
    assert!(SharedRecord::from_json(json!({"nested": {"value": 1}})).is_err());
    let record = SharedRecord::from_json(json!({"value": 1})).unwrap();
    assert!(record.set("value", json!([1])).is_err());
    assert_eq!(record.get("value"), Some(json!(1)));
}
