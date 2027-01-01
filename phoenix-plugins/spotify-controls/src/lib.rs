//! Port of SpotifyControls by Ven, afn, KraXen72 and Av32000.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;
#[path = "../../shared/song.rs"]
mod song;

use std::cell::{Cell, RefCell};

use exports::sunbird::plugin::ui_handler::Event;
use song::Song;
use sunbird::plugin::{
   gateway::{Payload, Subscription},
   host::{defer, now, sleep},
   http::{Method, Request, fetch},
   types::{Icon, Place},
   ui::{Panel, PanelButton, PanelProgress, UserPanel, add_user_panel, toast},
};

#[derive(Clone, Copy, sunbird_sdk::Tag)]
enum Hook {
   Sessions,
   Previous,
   Pause,
   Next,
   Tick,
}

thread_local! {
   static PANEL: RefCell<Option<UserPanel>> = const { RefCell::new(None) };
   static HOOKS: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   static SONG: RefCell<Option<Song>> = const { RefCell::new(None) };
   /// Set while paused from here: Discord drops a paused song from the presence.
   static PAUSED: Cell<bool> = const { Cell::new(false) };
   /// Counts songs, so only the newest one's clock keeps ticking.
   static TURN: Cell<u64> = const { Cell::new(0) };
   /// Spotify's token for the connected account. Never stored.
   static TOKEN: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn clock(ms: u64) -> String {
   format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

fn draw() {
   let panel = SONG.with_borrow(|song| {
      let song = song.as_ref()?;
      let button = |tag: Hook, label: &str, icon: &str| PanelButton {
         tag:    tag.into(),
         label:  label.to_owned(),
         icon:   Some(Icon::Svg(format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{icon}"/></svg>"#
         ))),
         active: false,
      };
      let length = song.end.saturating_sub(song.start);
      let paused = PAUSED.get();
      let progress = (length > 0 && !paused).then(|| {
         let at = now().saturating_sub(song.start).min(length);
         #[expect(clippy::cast_precision_loss, reason = "a share of a song's length")]
         let value = at as f32 / length as f32;
         PanelProgress { value, start: clock(at), end: clock(length) }
      });
      Some(Panel {
         image: song.cover.clone(),
         title: song.title.clone(),
         subtitle: song.artist.clone(),
         progress,
         buttons: vec![
            button(Hook::Previous, "Previous", "M6 5h2v14H6zM20 5v14L9 12z"),
            if paused {
               button(Hook::Pause, "Play", "M7 4v16l13-8z")
            } else {
               button(Hook::Pause, "Pause", "M6 5h4v14H6zM14 5h4v14h-4z")
            },
            button(Hook::Next, "Next", "M16 5h2v14h-2zM4 5v14l11-7z"),
         ],
      })
   });
   PANEL.with_borrow(|held| {
      if let Some(held) = held {
         held.update(panel.as_ref());
      }
   });
}

async fn token() -> Result<String, String> {
   if let Some(token) = TOKEN.with_borrow(Clone::clone) {
      return Ok(token);
   }
   let accounts = api::read("/users/@me/connections".to_owned()).await?;
   let account = accounts
      .items()
      .iter()
      .filter(|account| kit::string(account, "type").as_deref() == Some("spotify"))
      .find_map(|account| kit::string(account, "id"))
      .ok_or("connect Spotify in Discord's settings first")?;
   let answer = api::read(format!("/users/@me/connections/spotify/{account}/access-token")).await?;
   let token = kit::string(&answer, "access_token").ok_or("Discord gave no Spotify access")?;
   TOKEN.set(Some(token.clone()));
   Ok(token)
}

async fn press(tag: Hook) -> Result<(), String> {
   let (method, path) = match tag {
      Hook::Previous => (Method::Post, "previous"),
      Hook::Next => (Method::Post, "next"),
      Hook::Pause if PAUSED.get() => (Method::Put, "play"),
      Hook::Pause => (Method::Put, "pause"),
      _ => return Ok(()),
   };
   // A token lasts an hour, so a refused one is asked for again once.
   for fresh in [false, true] {
      if fresh {
         TOKEN.set(None);
      }
      let request = Request {
         method,
         url: format!("https://api.spotify.com/v1/me/player/{path}"),
         headers: vec![
            ("Authorization".to_owned(), format!("Bearer {}", token().await?)),
            ("Content-Length".to_owned(), "0".to_owned()),
         ],
         body: None,
      };
      let status = fetch(request).await.map_err(String::from)?.status;
      match status {
         200..300 => {
            PAUSED.set(path == "pause");
            draw();
            return Ok(());
         },
         401 => {},
         403 => return Err("Spotify only allows this on Premium".to_owned()),
         404 => return Err("Spotify isn't open anywhere".to_owned()),
         status => return Err(format!("it answered {status}")),
      }
   }
   Err("it refused Discord's access".to_owned())
}

struct SpotifyControls;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_read, http],
   platform: "desktop",
   description: "Shows the Spotify song you are playing above your account, with previous, pause and next. Needs Spotify Premium for the buttons",
   version: "0.1.0",
   author: "Ven, afn, KraXen72, Av32000, nin0dev",
   tags: Hook,
)]
impl Plugin for SpotifyControls {
   async fn init() -> Result<(), String> {
      PANEL.set(Some(add_user_panel(None)?));
      HOOKS.set(events::listen(&[(Hook::Sessions.into(), "SESSIONS_REPLACE")]));
      Ok(())
   }

   async fn gateway_event(_tag: Hook, payload: &Payload) {
      let new = song::playing(&payload.json());
      if new.is_none() && PAUSED.get() || SONG.with_borrow(|song| *song == new) {
         return;
      }
      PAUSED.set(false);
      let playing = new.is_some();
      SONG.set(new);
      TURN.set(TURN.get() + 1);
      draw();
      if playing {
         defer(Hook::Tick.into(), TURN.get());
      }
   }

   async fn deferred(_tag: Hook, turn: u64) {
      while TURN.get() == turn {
         sleep(1000).await;
         if TURN.get() == turn && !PAUSED.get() {
            draw();
         }
      }
   }

   async fn ui_event(tag: Hook, event: Event, _place: Place) {
      if matches!(event, Event::Press)
         && let Err(err) = press(tag).await
      {
         toast(&format!("Spotify: {err}"));
      }
   }
}
