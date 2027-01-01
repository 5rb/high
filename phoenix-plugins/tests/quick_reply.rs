use plugin_harness::scenario;
use plugin_harness::Message;
fn press(app: &plugin_harness::App, key: &str, shift: bool) -> Option<String> {
   let before = app.session().trace().iter().filter(|line| line.starts_with("start_gesture")).count();
   let line = app.session().trace().into_iter().find(|line| line.starts_with("add_shortcut") && line.contains(&format!("\"{key}\"")) && line.contains(&format!("shift: {shift}"))).expect("a shortcut");
   phoenix_runtime::wasm_button_pressed(crate::handle(&line, "add_shortcut "));
   app.elapse(std::time::Duration::from_millis(100));
   app.session().trace().into_iter().filter(|line| line.starts_with("start_gesture")).nth(before)
}
scenario!(walks_messages_both_ways, |app| {
   let channel = app.server().channel();
   channel.open();
   for (id, user) in [(900, 50), (901, app.me()), (902, 51), (903, app.me())] {
      app.cache_message(&Message::new(id).in_channel(channel.id()).by(user));
   }
   assert_eq!(press(app, "down", false), None);
   assert_eq!(press(app, "up", false).as_deref(), Some("start_gesture 902 Reply"));
   assert_eq!(press(app, "up", false).as_deref(), Some("start_gesture 900 Reply"));
   assert_eq!(press(app, "up", false), None);
   assert_eq!(press(app, "down", false).as_deref(), Some("start_gesture 902 Reply"));
   assert_eq!(press(app, "up", true).as_deref(), Some("start_gesture 903 Edit"));
   assert_eq!(press(app, "up", true).as_deref(), Some("start_gesture 901 Edit"));
});
