use plugin_harness::scenario;
use plugin_harness::Method;
use serde_json::json;
use crate::{answer, tab};
scenario!(lists_only_shared_groups, |app| {
   answer(app, Method::Get, "/users/@me/channels", &json!([
      { "id": "1", "type": 1, "recipients": [{ "id": "50", "username": "a" }] },
      { "id": "2", "type": 3, "name": "Crew", "recipients": [{ "id": "50", "username": "a" }] },
      { "id": "3", "type": 3, "name": null, "recipients": [{ "id": "50", "username": "a" }, { "id": "51", "username": "b" }] },
      { "id": "4", "type": 3, "name": "Others", "recipients": [{ "id": "51", "username": "b" }] },
   ]));
   let shown = tab(app, 50);
   assert!(shown.contains("Crew · 2 members") && shown.contains("a, b · 3 members") && !shown.contains("Others"), "{shown}");
   assert!(tab(app, 99).contains("You share no group DMs"));
});
