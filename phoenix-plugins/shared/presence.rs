//! The presence frames the client sends (op 3), for plugins with the `gateway_send` grant.
#![allow(dead_code)]

use serde_json::Value;

/// `d` with `change` made to it, None when it is no presence or nothing changed.
pub fn edit(d: &str, change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Option<String> {
   let before: Value = serde_json::from_str(d).ok()?;
   let mut after = before.clone();
   let fields = after.as_object_mut()?;
   fields.get("activities")?.as_array()?;
   change(fields);
   (after != before).then(|| after.to_string())
}

pub fn text<'a>(activity: &'a Value, key: &str) -> &'a str {
   activity.get(key).and_then(Value::as_str).unwrap_or("")
}
