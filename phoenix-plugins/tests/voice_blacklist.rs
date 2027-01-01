use plugin_harness::scenario;

use crate::{allow, sent, voice};

scenario!(disconnects_a_blocked_person_from_that_channel_only, |app| {
   let user = app.user();
   allow(app, user.id(), 200);
   voice(app, user.id(), Some(10), "");
   app.user_actions()[0].press(user);
   let kick = format!(r#"PATCH /guilds/500/members/{} {{"channel_id":null}}"#, user.id());
   assert_eq!(sent(app), [kick.clone()]);

   voice(app, user.id(), None, "");
   voice(app, user.id(), Some(11), "");
   assert_eq!(sent(app).len(), 1);
   voice(app, user.id(), Some(10), "");
   assert_eq!(sent(app), [kick.clone(), kick]);

   // The choice survives a restart.
   app.restart();
   voice(app, user.id(), Some(10), "");
   assert_eq!(sent(app).len(), 3);
});

scenario!(leaves_everyone_else_alone, |app| {
   let user = app.user();
   assert!(!app.user_actions()[0].shown_on(user));
   voice(app, user.id(), Some(10), "");
   assert!(app.user_actions()[0].shown_on(user));
   assert!(sent(app).is_empty());
});
