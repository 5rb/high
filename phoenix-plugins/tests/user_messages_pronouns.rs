use plugin_harness::scenario;
use phoenix_runtime::Decoration;
use plugin_harness::{Api, Message};
use serde_json::json;
scenario!(shows_them_once_looked_up, |app| {
   app.reply_with(Api::Profile { user: 50 }, 200, &json!({ "user_profile": { "pronouns": "they/them" } }));
   app.reply_with(Api::Profile { user: 51 }, 200, &json!({ "user_profile": { "pronouns": "" } }));
   for (id, user) in [(900, 50), (901, 51), (902, 50)] {
      app.draw_message(&Message::new(id).by(user));
      drop(app.decorations(Decoration::MessageHeader, id));
   }
   app.elapse(std::time::Duration::from_millis(3500));
   let text = |id: u64| {
      // The harness keeps only the message drawn last.
      app.draw_message(&Message::new(id).by(if id == 901 { 51 } else { 50 }));
      app.decorations(Decoration::MessageHeader, id).iter().map(|drawn| drawn.text()).collect::<String>()
   };
   assert_eq!([text(900), text(901), text(902)], ["they/them", "", "they/them"]);
   assert_eq!(app.requests().len(), 2, "one lookup each");
});
