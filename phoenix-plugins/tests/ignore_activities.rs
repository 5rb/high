use plugin_harness::scenario;
use crate::presence;
const LIST: &str = r#"[{"name":"Custom Status","type":4},{"name":"Secret Game","type":0},{"name":"Chess","type":0},{"name":"Spotify","type":2}]"#;
fn names() -> Vec<String> {
   presence(LIST, "online")["activities"].as_array().expect("a list").iter().map(|item| item["name"].as_str().expect("a name").to_owned()).collect()
}
scenario!(hides_what_is_listed, |app| {
   assert_eq!(names().len(), 4);
   app.setting("names").text("secret game\n");
   assert_eq!(names(), ["Custom Status", "Chess", "Spotify"]);
   app.setting("listening").switch(true);
   assert_eq!(names(), ["Custom Status", "Chess"]);
   app.setting("only").switch(true);
   assert_eq!(names(), ["Custom Status", "Secret Game"]);
});
