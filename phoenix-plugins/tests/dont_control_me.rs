use std::time::Duration;

use plugin_harness::scenario;

use crate::{allow, sent, voice};

scenario!(undoes_a_server_mute, |app| {
   allow(app, app.me(), 200);
   voice(app, app.me(), Some(10), "");
   voice(app, app.me(), Some(10), r#","self_mute":true"#);
   assert!(sent(app).is_empty());
   voice(app, app.me(), Some(10), r#","mute":true"#);
   assert_eq!(sent(app), [r#"PATCH /guilds/500/members/1 {"mute":false}"#]);
});

scenario!(goes_back_to_the_pin_unless_i_chose_to_move, |app| {
   allow(app, app.me(), 200);
   let server = app.server();
   let (home, away) = (server.channel(), server.channel());
   voice(app, app.me(), Some(home.id()), "");
   app.channel_actions()[0].press(home);
   voice(app, app.me(), Some(away.id()), "");
   let back = format!(r#"PATCH /guilds/500/members/1 {{"channel_id":"{}"}}"#, home.id());
   assert_eq!(sent(app), [back]);

   voice(app, app.me(), Some(home.id()), "");
   app.elapse(Duration::from_millis(1600));
   assert!(app.joins_voice(away));
   voice(app, app.me(), Some(away.id()), "");
   assert_eq!(sent(app).len(), 1);
});
