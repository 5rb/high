use plugin_harness::scenario;
use plugin_harness::{Api, Event, Message};
use serde_json::json;
fn text() -> &'static str { "look https://discord.com/channels/5/600/777 and https://discord.com/channels/5/600" }
scenario!(shows_new_links_in_the_open_channel_only, |app| {
   app.reply_with(Api::Messages { channel: 600 }, 200, &json!([
      { "id": "776", "content": "no", "author": { "id": "3", "username": "x" } },
      { "id": "777", "content": "the linked text", "author": { "id": "3", "username": "x", "global_name": "Ex" } },
   ]));
   let open = app.server().channel();
   open.open();
   app.gateway(Event::MessageCreate, &Message::new(8).in_channel(open.id() + 1).saying(text()));
   assert!(app.requests().is_empty());
   app.gateway(Event::MessageCreate, &Message::new(9).in_channel(open.id()).saying(text()));
   assert_eq!(app.requests(), [Api::Messages { channel: 600 }]);
   assert!(app.edited().is_some());
});
scenario!(says_when_it_cannot_read_it, |app| {
   app.reply(Api::Messages { channel: 600 }, 403);
   assert!(!app.action().shown_on(&Message::new(9).saying("https://discord.com/channels/5/600")));
   app.action().press(&Message::new(9).saying(text()));
   assert_eq!(app.toasts(), ["Could not show it: you don't have permission"]);
});
