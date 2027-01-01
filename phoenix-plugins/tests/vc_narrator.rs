use plugin_harness::scenario;

// The speech runs in `native/`, whose own tests cover it and the wording.
scenario!(keeps_the_messages_written, |app| {
   app.setting("joinMessage").text("hello {{USER}}");
   app.setting("rate").number(1.5);
   app.restart();
   crate::voice(app, app.me(), Some(10), "");
   assert!(app.toasts().is_empty());
});
