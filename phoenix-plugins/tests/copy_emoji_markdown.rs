use plugin_harness::scenario;
use plugin_harness::Message;
scenario!(copies_each_custom_emoji_once, |app| {
   let row = app.action();
   assert!(!row.shown_on(&Message::new(9).saying("hi <@5> <#6> <t:1:R> 😀")));
   let message = Message::new(9).saying("a <:one:11> <a:two:22> <:one:11>");
   assert!(row.shown_on(&message));
   row.press(&message);
   assert_eq!(app.copied(), ["<:one:11> <a:two:22>"]);
});
