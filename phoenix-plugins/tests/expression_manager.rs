use plugin_harness::scenario;
use plugin_harness::{Message, Method};
use serde_json::json;
use crate::{answer, sent};
scenario!(clones_to_the_picked_server, |app| {
   answer(app, Method::Get, "/users/@me/guilds", &json!([
      { "id": "1", "name": "Not mine", "owner": false, "permissions": "0" },
      { "id": "2", "name": "Zed", "owner": true, "permissions": "0" },
      { "id": "3", "name": "Able", "owner": false, "permissions": "1073741824" },
   ]));
   answer(app, Method::Post, "/guilds/2/emojis", &json!({}));
   app.page_at("https://cdn.discordapp.com/emojis/22.gif", "abcd");
   app.pick(1);
   app.pick(1);
   app.action().press(&Message::new(9).saying("<:one:11> <a:two:22>"));
   let post = sent(app).into_iter().find(|line| line.starts_with("POST")).expect("a request");
   assert!(post.contains(r#""image":"data:image/gif;base64,YWJjZA==""#) && post.contains(r#""name":"two""#), "{post}");
   assert_eq!(app.toasts(), ["Added :two: to Zed"]);
});
scenario!(adds_nothing_when_dismissed, |app| {
   answer(app, Method::Get, "/users/@me/guilds", &json!([{ "id": "2", "name": "Zed", "owner": true }]));
   app.action().press(&Message::new(9).saying("<:one:11>"));
   assert!(sent(app).iter().all(|line| line.starts_with("GET")));
});
