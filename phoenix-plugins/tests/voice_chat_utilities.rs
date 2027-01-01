use plugin_harness::scenario;

use crate::{GUILD, allow, sent, voice};

scenario!(changes_everyone_but_me, |app| {
   let channel = app.server().channel();
   let row = &app.channel_actions()[0];
   assert!(!row.shown_on(channel));
   let users = [app.user().id(), app.user().id()];
   voice(app, app.me(), Some(channel.id()), "");
   for user in users {
      allow(app, user, 200);
      voice(app, user, Some(channel.id()), "");
   }
   assert!(row.shown_on(channel));
   row.press_row(0, channel);
   let mut sent = sent(app);
   sent.sort();
   let mut want = users.map(|user| format!(r#"PATCH /guilds/{GUILD}/members/{user} {{"mute":true}}"#));
   want.sort();
   assert_eq!(sent, want);
   assert_eq!(app.toasts(), ["Mute all: done for 2"]);
});

scenario!(stops_at_the_first_refusal, |app| {
   let channel = app.server().channel();
   for user in [app.user().id(), app.user().id()] {
      allow(app, user, 403);
      voice(app, user, Some(channel.id()), "");
   }
   app.channel_actions()[0].press_row(5, channel);
   assert_eq!(sent(app).len(), 1);
   assert_eq!(app.toasts(), ["Disconnect all: 0 of 2, you don't have permission"]);
});
