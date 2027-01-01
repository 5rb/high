use plugin_harness::scenario;
use plugin_harness::{Message, Method};
use serde_json::json;
use crate::{answer, sent};
scenario!(greets_with_the_picked_sticker, |app| {
   answer(app, Method::Post, "/channels/500/greet", &json!({}));
   app.action().press_row(1, &Message::new(900).in_channel(500));
   assert_eq!(sent(app), [r#"POST /channels/500/greet {"message_reference":{"channel_id":"500","message_id":"900"},"sticker_ids":["751606379340365864"]}"#]);
});
