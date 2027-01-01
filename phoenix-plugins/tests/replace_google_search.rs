use plugin_harness::scenario;
use plugin_harness::Message;
scenario!(searches_with_the_picked_engine, |app| {
   assert!(!app.action().shown_on(&Message::new(9)));
   let message = Message::new(9).saying(" سلام a&b ");
   app.action().press(&message);
   app.setting("engine").pick("google");
   app.action().press(&message);
   let query = "%D8%B3%D9%84%D8%A7%D9%85%20a%26b";
   assert_eq!(app.opened(), [format!("https://duckduckgo.com/?q={query}"), format!("https://www.google.com/search?q={query}")]);
});
