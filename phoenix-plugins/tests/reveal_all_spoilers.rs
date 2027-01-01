use plugin_harness::scenario;
use plugin_harness::Message;
scenario!(reveals_text_outside_code, |app| {
   let row = app.action();
   assert!(!row.shown_on(&Message::new(9).saying("plain")));
   let message = Message::new(9).saying("||a|| `b||c` ||d||");
   assert!(row.shown_on(&message));
   row.press(&message);
   assert_eq!(app.toasts(), [""; 0]);
   assert_eq!(app.edited().expect("an update").content(), "a `b||c` d");
});
