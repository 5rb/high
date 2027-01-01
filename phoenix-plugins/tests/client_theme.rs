use plugin_harness::scenario;
scenario!(shades_the_color_picked, |app| {
   let css = || format!("{:?}", app.looks());
   assert!(css().contains("--bg-primary: #313338") && !css().contains("@mode light"), "{}", css());
   app.setting("color").text("#ff0000");
   assert!(css().contains("--bg-primary: #ff0000") && css().contains("--bg-tertiary: #d60000"), "{}", css());
   app.setting("color").text("#f0f0ff");
   assert!(css().contains("@mode light"), "{}", css());
   assert_eq!(app.looks().len(), 1);
});
