use plugin_harness::scenario;

scenario!(copies_the_mention, |app| {
   let user = app.user();
   let rows = app.user_actions();
   assert_eq!(rows.len(), 1);
   rows[0].press(user);
   assert_eq!(app.copied(), [format!("<@{}>", user.id())]);
});
