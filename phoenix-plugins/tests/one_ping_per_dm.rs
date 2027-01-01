use plugin_harness::{App, scenario};
use serde_json::Value;
use crate::event;

/// Whether the message `event` tells of reached Discord as a silent one.
fn silent(app: &App, id: u64, channel: u64, author: u64, extra: &str) -> bool {
   while app.session().taken().is_some() {}
   event(app, "MESSAGE_CREATE", &format!(
      r#"{{"id":"{id}","channel_id":"{channel}","content":"hi","flags":4,"mentions":[],"timestamp":"2026-01-01T00:00:00.000000+00:00","author":{{"id":"{author}","username":"a"}}{extra}}}"#
   ));
   let taken: Value = serde_json::from_str(&app.session().taken().expect("a message")).expect("JSON");
   let flags = taken["flags"].as_u64().expect("flags");
   assert_eq!(flags & 4, 4, "other flags stay");
   flags & 4096 != 0
}

scenario!(pings_once_until_read, |app| {
   let pal = app.user();
   let dm = app.dm_with(pal).id();
   assert!(!silent(app, 1, dm, pal.id(), ""));
   assert!(silent(app, 2, dm, pal.id(), ""));
   assert!(!silent(app, 3, 77, 60, ""), "another DM");
   assert!(!silent(app, 4, dm, app.me(), ""), "answering reads it");
   assert!(!silent(app, 5, dm, pal.id(), ""));
   assert!(silent(app, 6, dm, pal.id(), ""));
   assert!(!silent(app, 7, 9, 60, r#","guild_id":"8""#) && !silent(app, 8, 9, 60, r#","guild_id":"8""#), "servers stay");
});
scenario!(pings_for_what_i_allow, |app| {
   app.setting("channelToAffect").pick("user_dm");
   app.setting("allowMentions").switch(true);
   let group = r#","channel_type":3"#;
   assert!(!silent(app, 1, 70, 60, group) && !silent(app, 2, 70, 60, group));
   let me = format!(r#","mentions":[{{"id":"{}"}}]"#, app.me());
   assert!(!silent(app, 3, 71, 60, "") && silent(app, 4, 71, 60, ""));
   // A second `mentions` key wins, as serde reads it.
   assert!(!silent(app, 5, 71, 60, &me));
});
