use plugin_harness::scenario;
use plugin_harness::Message;
scenario!(leaves_plain_files_alone, |app| {
   assert!(!app.action().shown_on(&Message::new(9).file("a.ogg")));
   app.page_at("https://cdn.discordapp.com/", "sound");
   app.action().press(&Message::new(9).file("voice-message.ogg"));
   assert_eq!(app.toasts(), ["Saved"]);
   let saved = std::env::temp_dir().join("high-test-voice-message-9.ogg");
   assert_eq!(std::fs::read(&saved).expect("a file"), b"sound");
   std::fs::remove_file(saved).expect("removed");
});
