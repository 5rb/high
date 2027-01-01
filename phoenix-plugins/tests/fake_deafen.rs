use std::time::Duration;

use phoenix_runtime::{
   MountSlot,
   gateway::{SendAction, observe_send},
};
use plugin_harness::{App, scenario};

use crate::voice;

const JOINED: &str = r#"{"op":4,"d":{"guild_id":"5","channel_id":"6","self_mute":false,"self_deaf":false,"self_video":false}}"#;
const LEFT: &str = r#"{"op":4,"d":{"guild_id":null,"channel_id":null,"self_mute":false,"self_deaf":false,"self_video":false}}"#;

fn toggles(app: &App) -> usize {
   app.session().trace().iter().filter(|line| line.contains("ToggleDeafen")).count()
}

fn told(app: &App, what: &str) -> bool {
   app.session().trace().iter().any(|line| line.contains(what))
}

scenario!(changes_what_others_see_only_while_on, |app| {
   assert_eq!(observe_send(JOINED), SendAction::Pass);

   app.button(MountSlot::AccountActions).press();
   assert_eq!(app.button(MountSlot::AccountActions).label(), "Stop Fake Deafen");
   let SendAction::Replace(frame) = observe_send(JOINED) else {
      panic!("the frame went out unchanged");
   };
   assert!(frame.contains(r#""self_deaf":true"#) && frame.contains(r#""self_mute":true"#), "{frame}");
   assert!(frame.contains(r#""channel_id":"6""#) && frame.contains(r#""self_video":false"#), "{frame}");
   voice(app, app.me(), Some(6), r#","self_mute":true,"self_deaf":true"#);
   app.elapse(Duration::from_millis(1000));
   assert_eq!(toggles(app), 2);
   assert!(told(app, "others see it"), "{:?}", app.session().trace());
   app.elapse(Duration::from_millis(3000));

   app.button(MountSlot::AccountActions).press();
   assert_eq!(app.button(MountSlot::AccountActions).label(), "Fake Deafen");
   assert_eq!(observe_send(JOINED), SendAction::Pass);
   assert_eq!(observe_send(LEFT), SendAction::Pass);
   app.elapse(Duration::from_millis(5000));
   assert_eq!(toggles(app), 4);
});

scenario!(leaving_goes_out_unchanged_while_on, |app| {
   app.button(MountSlot::AccountActions).press();
   assert_eq!(observe_send(LEFT), SendAction::Pass);
   app.elapse(Duration::from_millis(5000));
   assert!(told(app, "for your next call"), "{:?}", app.session().trace());
});

scenario!(says_when_discord_does_not_confirm, |app| {
   app.button(MountSlot::AccountActions).press();
   observe_send(JOINED);
   app.elapse(Duration::from_millis(5000));
   assert!(told(app, "has not confirmed"), "{:?}", app.session().trace());
});
