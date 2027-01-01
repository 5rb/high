use phoenix_runtime::Control;
use plugin_harness::{App, scenario};

// The simulator has no sound and allows no native code, so this covers the
// page. `high-audio/native` tests the engine.

fn switches(_: &App) -> Vec<(String, bool)> {
   phoenix_runtime::plugins()
      .into_iter()
      .find(|plugin| plugin.name == "high-audio")
      .expect("the plugin")
      .settings
      .into_iter()
      .map(|setting| match setting.control {
         Control::Switch(on) => (setting.key, on),
         other => panic!("{other:?}"),
      })
      .collect()
}

scenario!(offers_the_filters_and_a_tone_that_starts_off, |app| {
   assert_eq!(switches(&app), [("noise".into(), true), ("echo".into(), true), ("cut".into(), true), ("gain".into(), false), ("tone".into(), false)]);
   app.setting("echo").switch(false);
   app.restart();
   assert_eq!(switches(&app)[1], ("echo".into(), false));
   assert!(app.toasts().is_empty());
   // Nothing native runs here, and it says so instead of doing nothing.
   app.setting("tone").switch(true);
   assert_eq!(app.toasts().len(), 1);
   app.restart();
   assert_eq!(switches(&app)[4], ("tone".into(), true));
});
