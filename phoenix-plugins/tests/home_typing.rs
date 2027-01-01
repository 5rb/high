use plugin_harness::scenario;
use crate::event;
scenario!(tells_once_for_a_dm_i_do_not_have_open, |app| {
   let user = app.user();
   user.display_name("Pal");
   let dm = app.dm_with(user);
   let typing = |channel: u64, user: u64, extra: &str| event(app, "TYPING_START",
      &format!(r#"{{"channel_id":"{channel}","user_id":"{user}","timestamp":1{extra}}}"#));
   typing(dm.id(), app.me(), "");
   typing(5, user.id(), r#","guild_id":"7""#);
   assert!(app.banners().is_empty());
   typing(dm.id(), user.id(), "");
   typing(dm.id(), user.id(), "");
   assert_eq!(app.banners().len(), 1);
   assert_eq!(app.banners()[0].title, "Pal is typing…");
   let other = app.dm_with(app.user());
   other.open();
   typing(other.id(), user.id(), "");
   assert_eq!(app.banners().len(), 1);
});
