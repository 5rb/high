use plugin_harness::scenario;
use phoenix_runtime::{Gesture, HeldKeys};
use plugin_harness::{Api, Host, Message};
const BACKSPACE: HeldKeys = HeldKeys { backspace: true, shift: false, ctrl: false, alt: false };
scenario!(deletes_edits_and_replies, |app| {
   if !matches!(app.host(), Host::Windows) { return; }
   app.reply(Api::DeleteMessage { channel: 500, message: 900 }, 204);
   let mine = Message::new(900).in_channel(500).by(app.me());
   assert!(!app.click(&mine, HeldKeys::default()));
   assert!(app.click(&mine, BACKSPACE));
   assert_eq!(app.requests(), [Api::DeleteMessage { channel: 500, message: 900 }]);
   assert_eq!(app.double_tap(&mine), Some(Gesture::Edit));
   assert_eq!(app.double_tap(&Message::new(901)), Some(Gesture::Reply));
   app.setting("delete").switch(false);
   app.setting("reply").switch(false);
   assert!(!app.click(&mine, BACKSPACE));
   assert_eq!(app.double_tap(&Message::new(901)), None);
});
