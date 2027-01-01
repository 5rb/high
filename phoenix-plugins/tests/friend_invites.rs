use plugin_harness::scenario;
use plugin_harness::{Api, Method};
use serde_json::json;
use crate::{answer, sent};
const PATH: &str = "/users/@me/invites";
scenario!(makes_lists_and_revokes, |app| {
   answer(app, Method::Post, PATH, &json!({ "code": "abc", "uses": 0, "max_uses": 5 }));
   answer(app, Method::Get, PATH, &json!([]));
   app.reply(Api::Other { method: Method::Delete, path: PATH.to_owned() }, 403);
   for name in ["create-friend-invite", "view-friend-invites", "revoke-friend-invites"] {
      drop(app.command(name, ""));
   }
   assert_eq!(app.toasts(), [
      "https://discord.gg/abc · used 0 of 5",
      "You have no friend invites",
      "That didn't work: you don't have permission",
   ]);
   assert_eq!(sent(app).len(), 3);
});
