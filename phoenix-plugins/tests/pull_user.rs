use plugin_harness::scenario;

use crate::{allow, sent, voice};

scenario!(pulls_only_picked_people_when_i_move, |app| {
   let (friend, other) = (app.user(), app.user());
   allow(app, friend.id(), 200);
   voice(app, app.me(), Some(10), "");
   voice(app, friend.id(), Some(10), "");
   voice(app, other.id(), Some(10), "");
   app.user_actions()[0].press(friend);
   assert!(sent(app).is_empty());

   voice(app, app.me(), Some(11), "");
   assert_eq!(sent(app), [format!(
      r#"PATCH /guilds/500/members/{} {{"channel_id":"11"}}"#,
      friend.id()
   )]);

   // Muting myself is no move, and neither is them leaving on their own.
   voice(app, app.me(), Some(11), r#","mute":true"#);
   voice(app, friend.id(), Some(12), "");
   assert_eq!(sent(app).len(), 1);

   app.user_actions()[0].press(friend);
   voice(app, app.me(), Some(10), "");
   assert_eq!(sent(app).len(), 1);
});

scenario!(does_nothing_for_someone_outside_voice, |app| {
   let friend = app.user();
   app.user_actions()[0].press(friend);
   voice(app, app.me(), Some(10), "");
   voice(app, app.me(), Some(11), "");
   assert!(sent(app).is_empty());
});
