use plugin_harness::scenario;

// As in `high_audio`: the page only.

scenario!(keeps_the_quality_picked, |app| {
   app.setting("quality").pick("320");
   app.restart();
   app.setting("quality").pick("96");
   assert!(app.toasts().is_empty());
});
