use plugin_harness::scenario;
use phoenix_runtime::MountSlot;
use crate::event;
scenario!(lists_my_viewers_only, |app| {
   let user = app.user();
   user.display_name("Pal");
   let update = |streamer: u64, viewers: &str| event(app, "STREAM_UPDATE",
      &format!(r#"{{"stream_key":"guild:5:6:{streamer}","region":"x","viewer_ids":[{viewers}],"paused":false}}"#));
   update(user.id(), "\"1\"");
   assert_eq!(app.toasts(), [""; 0]);
   update(app.me(), &format!("\"{}\"", user.id()));
   assert_eq!(app.button(MountSlot::AccountActions).label(), "1 watching");
   app.button(MountSlot::AccountActions).press();
   assert_eq!(app.page().texts(), ["Pal"]);
   update(app.me(), "");
   assert_eq!(app.button(MountSlot::AccountActions).label(), "0 watching");
   assert_eq!(app.toasts(), ["Pal is watching", "Pal stopped watching"]);
});
