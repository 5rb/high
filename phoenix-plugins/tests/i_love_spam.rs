use plugin_harness::{Read, scenario};
use serde_json::{Value, json};
use crate::event;
scenario!(takes_only_the_spammer_flag, |app| {
   let message = |id: &str, flags: u64| json!({ "id": id, "channel_id": "1", "content": "", "timestamp": "2026-01-01T00:00:00.000000+00:00",
      "author": { "id": "50", "username": "a", "public_flags": flags } });
   while app.session().taken().is_some() {}
   event(app, "MESSAGE_CREATE", &message("900", 1 << 20 | 64).to_string());
   let taken: Value = serde_json::from_str(&app.session().taken().expect("a message")).expect("JSON");
   assert_eq!(taken["author"]["public_flags"], 64);
   let history: Vec<Value> = app.reads(Read::Messages { channel: 1 }, &json!([message("901", 1 << 20), message("902", 128)]));
   assert_eq!((&history[0]["author"]["public_flags"], &history[1]["author"]["public_flags"]), (&json!(0), &json!(128)));
});
