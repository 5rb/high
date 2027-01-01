//! What the account plays on Spotify, as its own presence tells.
#![allow(dead_code)]

use crate::{kit, sunbird::plugin::json::Value};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Song {
   pub track:  String,
   pub title:  String,
   pub artist: String,
   pub album:  Option<String>,
   pub by:     Option<String>,
   pub cover:  Option<String>,
   pub start:  u64,
   pub end:    u64,
}

/// The song in a `SESSIONS_REPLACE` payload, a list of the account's sessions.
pub fn playing(sessions: &Value) -> Option<Song> {
   sessions.items().iter().flat_map(|session| kit::items(session, "activities")).find_map(|activity| {
      if kit::string(&activity, "name")? != "Spotify" {
         return None;
      }
      let metadata = activity.get("metadata");
      let times = activity.get("timestamps");
      let time = |key| times.as_ref().and_then(|times| kit::id(times, key)).unwrap_or(0);
      Some(Song {
         track:  kit::string(&activity, "sync_id")?,
         title:  kit::string(&activity, "details").unwrap_or_default(),
         artist: kit::string(&activity, "state").unwrap_or_default().replace("; ", ", "),
         album:  metadata.as_ref().and_then(|metadata| kit::string(metadata, "album_id")),
         by:     metadata.as_ref().and_then(|metadata| kit::items(metadata, "artist_ids").first()?.text()),
         cover:  activity
            .get("assets")
            .and_then(|assets| kit::string(&assets, "large_image"))
            .and_then(|image| Some(format!("https://i.scdn.co/image/{}", image.strip_prefix("spotify:")?))),
         start:  time("start"),
         end:    time("end"),
      })
   })
}
