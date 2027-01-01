use plugin_harness::scenario;
use crate::presence;
const GAME: &str = r#"[{"name":"Chess","type":0}]"#;
scenario!(only_while_playing, |app| {
   assert_eq!(presence("[]", "online")["status"], "online");
   assert_eq!(presence(r#"[{"name":"Spotify","type":2}]"#, "online")["status"], "online");
   assert_eq!(presence(GAME, "online")["status"], "dnd");
   assert_eq!(presence(GAME, "invisible")["status"], "invisible");
   app.setting("status").pick("idle");
   app.setting("invisible").switch(false);
   assert_eq!(presence(GAME, "invisible")["status"], "idle");
});
