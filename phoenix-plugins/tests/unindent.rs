use plugin_harness::scenario;
use plugin_harness::{Event, Message};
scenario!(trims_sent_and_received_code, |app| {
   let code = "see ```rs\n    a\n\n      b\n    ``` ok";
   let want = "see ```rs\na\n\n  b\n``` ok";
   assert_eq!(app.send(code).as_deref(), Some(want));
   let got = app.receive(Event::MessageCreate, &Message::new(9).saying(code)).expect("kept");
   assert_eq!(got.content(), want);
   for same in ["    no code", "```\n    never closed", "`x`"] {
      assert_eq!(app.send(same).as_deref(), Some(same));
   }
});
