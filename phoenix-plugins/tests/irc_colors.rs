use plugin_harness::scenario;
use phoenix_runtime::Decoration;
use plugin_harness::Message;
scenario!(one_color_per_person, |app| {
   let tint = |id: u64| {
      // The harness keeps only the message drawn last.
      app.draw_message(&Message::new(id).by(if id == 901 { 51 } else { 50 }));
      app.decorations(Decoration::MessageText, id)[0].tint.expect("a color")
   };
   assert_eq!(tint(900), tint(902));
   assert_ne!(tint(900), tint(901));
   assert_eq!(tint(900) >> 24, 204);
   app.setting("lightness").number(100.0);
   assert_eq!(tint(900), 0xCCFF_FFFF);
});
