use plugin_harness::scenario;
use plugin_harness::Message;
scenario!(saves_the_file, |app| {
   assert!(!app.action().shown_on(&Message::new(9)));
   app.page_at("https://cdn.discordapp.com/", &"x".repeat(600_000));
   app.action().press(&Message::new(9).file("big one.bin"));
   assert_eq!(app.toasts(), ["Saved"]);
   let saved = std::env::temp_dir().join("high-test-big one.bin");
   assert_eq!(std::fs::read(&saved).expect("a file").len(), 600_000);
   std::fs::remove_file(saved).expect("removed");
});
