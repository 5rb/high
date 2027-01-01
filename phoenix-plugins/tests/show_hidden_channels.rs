use plugin_harness::{Method, scenario};
use serde_json::json;
use crate::answer;
scenario!(lists_what_i_cannot_see, |app| {
   let server = app.server();
   let id = server.id().to_string();
   let path = |rest: &str| format!("/guilds/{id}{rest}");
   answer(app, Method::Get, &path(""), &json!({ "name": "Club", "owner_id": "9", "roles": [
      { "id": id, "name": "@everyone", "permissions": "1024" },
      { "id": "70", "name": "Staff", "permissions": "0" }, { "id": "71", "name": "Mine", "permissions": "0" } ] }));
   answer(app, Method::Get, &format!("/users/@me/guilds/{id}/member"), &json!({ "user": { "id": "1" }, "roles": ["71"] }));
   let deny = json!({ "id": id, "type": 0, "allow": "0", "deny": "1024" });
   let open = |to: &str| json!({ "id": to, "type": 0, "allow": "1024", "deny": "0" });
   answer(app, Method::Get, &path("/channels"), &json!([
      { "id": "10", "type": 4, "name": "Office", "position": 0, "permission_overwrites": [deny] },
      { "id": "11", "type": 0, "name": "staff-chat", "topic": "plans", "position": 1, "parent_id": "10", "permission_overwrites": [deny, open("70")] },
      { "id": "12", "type": 0, "name": "my-room", "position": 2, "permission_overwrites": [deny, open("71")] },
      { "id": "13", "type": 2, "name": "Quiet", "position": 3, "permission_overwrites": [deny] },
      { "id": "14", "type": 0, "name": "general", "position": 4, "permission_overwrites": [] },
   ]));
   app.server_actions()[0].press(server);
   let page = app.page();
   assert_eq!(page.title(), "Hidden channels in Club", "{:?}", app.toasts());
   assert_eq!(page.texts(), ["No category", "🔊 Quiet", "Office", "# staff-chat", "plans", "Open to: Staff"]);
});
