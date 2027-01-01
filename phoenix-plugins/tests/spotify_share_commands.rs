use plugin_harness::scenario;
use phoenix_runtime::CommandOutcome;
use crate::{SONG, event};
scenario!(sends_what_plays, |app| {
   assert_eq!(app.command("track", ""), CommandOutcome::Nothing);
   event(app, "SESSIONS_REPLACE", SONG);
   for (name, link) in [("track", "track/tr4ck"), ("album", "album/alb"), ("artist", "artist/art")] {
      assert_eq!(app.command(name, ""), CommandOutcome::Send(format!("https://open.spotify.com/{link}")));
   }
   event(app, "SESSIONS_REPLACE", "[]");
   assert_eq!(app.command("track", ""), CommandOutcome::Nothing);
});
