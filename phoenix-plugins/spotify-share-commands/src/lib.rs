//! Port of SpotifyShareCommands by katlyn.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;
#[path = "../../shared/song.rs"]
mod song;

use std::cell::RefCell;

use exports::sunbird::plugin::commands_handler::Outcome;
use song::Song;
use sunbird::plugin::{commands::{Command, register}, gateway::{Payload, Subscription}, types::Place};

#[derive(Clone, Copy, sunbird_sdk::Tag)]
enum Hook {
   Sessions,
   Track,
   Album,
   Artist,
}

thread_local! {
   static HELD: RefCell<Option<(Vec<Command>, Vec<Subscription>)>> = const { RefCell::new(None) };
   static SONG: RefCell<Option<Song>> = const { RefCell::new(None) };
}

struct SpotifyShareCommands;

#[sunbird_sdk::plugin(
   grants: [gateway],
   description: "Sends the Spotify track, album or artist you are playing with /track, /album and /artist",
   version: "0.1.0",
   author: "katlyn",
   tags: Hook,
)]
impl Plugin for SpotifyShareCommands {
   async fn init() -> Result<(), String> {
      let commands = [(Hook::Track, "track"), (Hook::Album, "album"), (Hook::Artist, "artist")]
         .into_iter()
         .map(|(tag, name)| {
            register(tag.into(), name, &format!("Send the Spotify {name} you are playing"), None)
               .map_err(|err| format!("/{name}: {err:?}"))
         })
         .collect::<Result<Vec<_>, _>>()?;
      HELD.set(Some((commands, events::listen(&[(Hook::Sessions.into(), "SESSIONS_REPLACE")]))));
      Ok(())
   }

   async fn gateway_event(_tag: Hook, payload: &Payload) {
      SONG.set(song::playing(&payload.json()));
   }

   async fn command(tag: Hook, _args: String, _place: Place) -> Outcome {
      let Some(song) = SONG.with_borrow(Clone::clone) else {
         return Outcome::Reply("Nothing is playing on Spotify, or Discord hasn't said so yet".to_owned());
      };
      let (kind, id) = match tag {
         Hook::Album => ("album", song.album),
         Hook::Artist => ("artist", song.by),
         _ => ("track", Some(song.track)),
      };
      id.map_or_else(
         || Outcome::Reply(format!("Spotify didn't name the {kind}")),
         |id| Outcome::Send(format!("https://open.spotify.com/{kind}/{id}")),
      )
   }
}
