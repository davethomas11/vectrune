//! Shared, variable-shaped scalar records for native host results.

use std::cell::RefCell;
use std::rc::Rc;

use serde::{Serialize, Serializer};
use serde_json::{Map, Value};

#[derive(Clone, Debug)]
pub struct SharedRecord(Rc<RefCell<Map<String, Value>>>);

impl SharedRecord {
    pub fn from_json(value: Value) -> Result<Self, String> {
        let Value::Object(fields) = value else {
            return Err(String::from("shared record must be an object"));
        };
        if fields.values().any(|value| !is_scalar(value)) {
            return Err(String::from("shared record fields must be scalar or null"));
        }
        Ok(Self(Rc::new(RefCell::new(fields))))
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        self.0.borrow().get(name).cloned()
    }

    pub fn set(&self, name: &str, value: Value) -> Result<(), String> {
        if !is_scalar(&value) {
            return Err(String::from("shared record fields must be scalar or null"));
        }
        self.0.borrow_mut().insert(name.to_owned(), value);
        Ok(())
    }
}

fn is_scalar(value: &Value) -> bool {
    value.is_null() || value.is_boolean() || value.is_number() || value.is_string()
}

impl Serialize for SharedRecord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.borrow().serialize(serializer)
    }
}
