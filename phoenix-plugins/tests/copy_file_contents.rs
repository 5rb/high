use plugin_harness::scenario;
use plugin_harness::Message;
scenario!(copies_the_picked_text_file, |app| {
   let row = app.action();
   assert!(!row.shown_on(&Message::new(9).file("a.png")));
   let message = Message::new(9).file("a.txt").file("b.png").file("c.rs");
   app.page_at("https://cdn.discordapp.com/attachments/9/3/", "fn main() {}");
   app.pick(1);
   row.press(&message);
   assert_eq!(app.copied(), ["fn main() {}"]);
});
scenario!(says_when_the_server_refuses, |app| {
   app.web("https://cdn.discordapp.com/", 404, &"gone");
   app.action().press(&Message::new(9).file("a.txt"));
   assert_eq!(app.toasts(), ["Could not copy: the server answered 404"]);
});
