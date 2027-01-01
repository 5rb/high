use plugin_harness::scenario;
use serde_json::json;
use crate::presence;
scenario!(adds_what_i_wrote, |app| {
   assert_eq!(presence("[]", "online")["activities"], json!([]));
   app.setting("name").text("My thing");
   app.setting("kind").pick("watching");
   app.setting("details").text("line");
   app.setting("app").text("not a number");
   assert_eq!(presence("[]", "online")["activities"], json!([{ "name": "My thing", "type": 3, "flags": 1, "details": "line" }]));
   app.setting("app").text("123");
   app.setting("large").text("456");
   assert_eq!(presence("[]", "online")["activities"][0]["assets"], json!({ "large_image": "456" }));
});
