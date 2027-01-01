use plugin_harness::scenario;
use plugin_harness::Method;
use serde_json::json;
use crate::{SONG, answer, event, traced};
fn press(app: &plugin_harness::App, label: &str) {
   let line = traced(app, "show_user_panel").expect("a panel");
   let at = line.find(&format!("label: \"{label}\"")).unwrap_or_else(|| panic!("no {label}: {line}"));
   let id = line[..at].rfind("id: ").expect("an id");
   phoenix_runtime::wasm_button_pressed(crate::handle(&line[id..], "id: "));
   app.elapse(std::time::Duration::from_millis(200));
}
scenario!(shows_the_song_and_pauses_it, |app| {
   answer(app, Method::Get, "/users/@me/connections", &json!([{ "type": "github", "id": "x" }, { "type": "spotify", "id": "me" }]));
   answer(app, Method::Get, "/users/@me/connections/spotify/me/access-token", &json!({ "access_token": "t" }));
   app.page_at("https://api.spotify.com/v1/me/player/", "");
   assert!(app.panel().is_none());
   event(app, "SESSIONS_REPLACE", SONG);
   let panel = app.panel().expect("a panel");
   assert_eq!((panel.title.as_str(), panel.subtitle.as_str()), ("Song", "One, Two"));
   press(app, "Pause");
   event(app, "SESSIONS_REPLACE", "[]");
   assert!(app.panel().is_some(), "a paused song stays");
   press(app, "Play");
   press(app, "Next");
   assert_eq!(app.fetched(), ["pause", "play", "next"].map(|path| format!("https://api.spotify.com/v1/me/player/{path}")));
   event(app, "SESSIONS_REPLACE", "[]");
   assert!(app.panel().is_none());
   assert_eq!(app.toasts(), [""; 0]);
});
scenario!(says_when_nothing_is_connected, |app| {
   answer(app, Method::Get, "/users/@me/connections", &json!([]));
   event(app, "SESSIONS_REPLACE", SONG);
   press(app, "Next");
   assert_eq!(app.toasts(), ["Spotify: connect Spotify in Discord's settings first"]);
});
