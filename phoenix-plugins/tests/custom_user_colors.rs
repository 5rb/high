use plugin_harness::scenario;
use phoenix_runtime::Decoration;
use plugin_harness::Message;
scenario!(colors_until_removed, |app| {
   let user = app.user();
   app.draw_message(&Message::new(900).by(user.id()));
   let tint = |app: &plugin_harness::App| app.decorations(Decoration::MessageText, 900).first().and_then(|drawn| drawn.tint);
   assert_eq!(tint(app), None);
   assert_eq!(app.user_actions()[0].children(user).len(), 10);
   app.user_actions()[0].press_row(5, user);
   assert_eq!(tint(app), Some(0xFF34_98DB));
   app.restart();
   app.draw_message(&Message::new(900).by(user.id()));
   assert_eq!(tint(app), Some(0xFF34_98DB));
   app.user_actions()[0].press_row(10, user);
   assert_eq!(tint(app), None);
});
