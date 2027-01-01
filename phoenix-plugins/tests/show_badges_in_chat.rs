use plugin_harness::scenario;
use phoenix_runtime::Decoration;
use crate::event;
scenario!(draws_the_badges_a_message_tells_of, |app| {
   assert!(app.decorations(Decoration::AuthorName, 50).is_empty());
   event(app, "MESSAGE_CREATE", r#"{"id":"900","channel_id":"1","content":"","timestamp":"2026-01-01T00:00:00.000000+00:00","author":{"id":"50","username":"a","public_flags":4194368}}"#);
   let drawn = app.decorations(Decoration::AuthorName, 50);
   assert_eq!(drawn[0].text(), " [HypeSquad Bravery] [Active Developer]");
   assert!(app.decorations(Decoration::AuthorName, 51).is_empty());
});
