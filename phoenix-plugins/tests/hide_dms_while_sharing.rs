use plugin_harness::{App, scenario};
use serde_json::Value;
use crate::{event, voice};

// The hiding runs in `native/`, whose own tests capture the screen. One test here
// runs the real library, which once crashed Discord by keeping a pointer of high's.

/// Whether a message from someone reaches Discord as a silent one.
fn silent(app: &App, id: u64, author: u64, extra: &str) -> bool {
   while app.session().taken().is_some() {}
   event(app, "MESSAGE_CREATE", &format!(
      r#"{{"id":"{id}","channel_id":"70","content":"hi","flags":4,"mentions":[],"timestamp":"2026-01-01T00:00:00.000000+00:00","author":{{"id":"{author}","username":"a"}}{extra}}}"#
   ));
   let taken: Value = serde_json::from_str(&app.session().taken().expect("a message")).expect("JSON");
   taken["flags"].as_u64().expect("flags") & 4096 != 0
}

fn stream(app: &App, name: &str, user: u64) {
   event(app, name, &format!(r#"{{"stream_key":"guild:5:10:{user}","region":"x","viewer_ids":[],"paused":false}}"#));
}

const SHARING: &str = r#","self_stream":true"#;

scenario!(silences_dms_only_while_i_share, |app| {
   let me = app.me();
   assert!(!silent(app, 1, 60, ""));
   voice(app, 60, Some(10), SHARING);
   stream(app, "STREAM_CREATE", 60);
   assert!(!silent(app, 2, 60, ""), "someone else shares");

   voice(app, me, Some(10), "");
   stream(app, "STREAM_CREATE", me);
   assert!(silent(app, 3, 60, ""));
   // The library does not run here, and it must not claim to hide anything.
   assert_eq!(app.toasts(), [""; 0]);
   let said = crate::traced(app, "banner");
   assert!(said.is_some_and(|line| line.contains("NOT hidden")), "{:?}", app.session().trace());
   voice(app, me, Some(10), "");
   assert!(silent(app, 4, 60, ""), "a late voice state");
   assert!(!silent(app, 5, 60, r#","guild_id":"8""#), "servers stay");
   assert!(!silent(app, 6, me, ""), "mine stay");
   voice(app, me, Some(10), SHARING);
   stream(app, "STREAM_DELETE", me);
   assert!(!silent(app, 7, 60, ""));

   voice(app, me, Some(10), SHARING);
   assert!(silent(app, 8, 60, ""));
   voice(app, me, None, "");
   assert!(!silent(app, 9, 60, ""), "left the call");
});

scenario!(can_leave_notifications_alone, |app| {
   app.setting("quiet").switch(false);
   voice(app, app.me(), Some(10), SHARING);
   assert!(!silent(app, 1, 60, ""));
});

scenario!(runs_the_real_library, |app| {
   // Accepted already, and beside the plugin as high-setup leaves it.
   let home = phoenix_runtime::state().expect("a home").home.clone();
   let dist = std::path::PathBuf::from(std::env::var_os("SUNBIRD_PLUGINS").expect("plugins"));
   let hash = std::fs::read_to_string(dist.join("hide-dms-while-sharing.sha256")).unwrap();
   let hash = hash.trim();
   std::fs::create_dir_all(home.join("native")).unwrap();
   std::fs::copy(dist.join("hide-dms-while-sharing.dll"), home.join("native").join(format!("{hash}.dll"))).unwrap();
   std::fs::write(
      home.join("native.json"),
      format!(r#"{{"hide-dms-while-sharing":{{"libraries":["{hash}"],"running":[]}}}}"#),
   ).unwrap();
   // Left from 0.1.0, which could hide all of Discord.
   std::fs::write(
      home.join("plugins.json"),
      r#"{"settings":{"hide-dms-while-sharing":{"everything":true}}}"#,
   ).unwrap();
   app.restart();
   for _ in 0..3 {
      stream(app, "STREAM_CREATE", app.me());
      app.elapse(std::time::Duration::from_secs(3));
      assert_eq!(app.toasts().last().map(String::as_str), Some("Viewers can't see your DMs"), "{:?}", app.session().trace());
      stream(app, "STREAM_DELETE", app.me());
   }
});
