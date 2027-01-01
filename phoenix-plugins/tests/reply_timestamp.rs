use phoenix_runtime::Decoration;
use plugin_harness::{Read, scenario};
use serde_json::{Value, json};
use crate::event;
scenario!(tells_when_the_answered_message_was_sent, |app| {
   let id = |ms: u64| ((ms - 1_420_070_400_000) << 22).to_string();
   // 2026-01-05 12:00 UTC, twenty minutes before and three days before.
   let noon = 1_767_614_400_000_u64;
   let message = |at: u64, to: u64| json!({ "id": id(at), "channel_id": "1", "content": "", "type": 19,
      "timestamp": "2026-01-05T12:00:00.000000+00:00", "author": { "id": "50", "username": "a" },
      "message_reference": { "message_id": id(to), "channel_id": "1" } });
   let shown = |at: u64| app.decorations(Decoration::MessageHeader, id(at).parse().expect("an id")).first().map(|drawn| drawn.text());
   event(app, "MESSAGE_CREATE", &message(noon, noon - 1_200_000).to_string());
   let same = shown(noon).expect("a time");
   assert!(same.starts_with(" ↩ ") && same.ends_with(":40") && same.chars().count() == 8, "{same}");
   let _: Vec<Value> = app.reads(Read::Messages { channel: 1 }, &[message(noon + 5, noon - 3 * 86_400_000)]);
   let old = shown(noon + 5).expect("a time");
   assert!(old.starts_with(" ↩ 2026-01-0") && old.ends_with(":00"), "{old}");
   assert!(shown(noon + 9).is_none());
});
