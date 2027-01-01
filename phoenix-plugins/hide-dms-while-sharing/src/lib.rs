//! While you share your screen, viewers see a blurred window where Discord is
//! as long as a DM is open. You keep seeing the DM. `native/` does the hiding.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::BTreeSet};

use exports::sunbird::plugin::rewrite_handler::Verdict;
use sunbird::plugin::{
   entities::MessageFlags,
   gateway::{Payload, Subscription},
   host::{current_user, defer, sleep},
   native,
   rewrite::intercept,
   stores::{Cell, sql},
   ui::{notify, toast},
};

/// `dist/hide-dms-while-sharing.dll`, which high-setup puts beside the plugin.
/// Nothing answers at the address.
const LIBRARY: &str = include_str!("../native.sha256");
const ADDRESS: &str = "https://high.invalid/hide-dms-while-sharing.dll";

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "everything",
      title = "Hide all of Discord",
      description = "The whole time you share, not only while a DM is open",
      default = false
   )]
   everything: bool,
   #[setting(
      key = "quiet",
      title = "Silence DM notifications",
      description = "While you share, DMs arrive as silent messages, so no banner shows their text",
      default = true
   )]
   quiet:      bool,
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   Voice,
   Start,
   End,
   Channel,
   Message,
}

#[derive(Default)]
struct State {
   hooks:   Vec<Subscription>,
   library: Option<u32>,
   /// Between my STREAM_CREATE and STREAM_DELETE.
   stream:  bool,
   /// `self_stream` in my voice state.
   flag:    bool,
   told:    bool,
   warned:  bool,
   dms:     BTreeSet<u64>,
   /// The open chat by the cache, and how many looks in a row found it.
   open:    (Option<u64>, u32),
}

impl State {
   const fn sharing(&self) -> bool {
      self.stream || self.flag
   }
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

fn call(name: &str, arg: &str) -> Option<String> {
   let library = STATE.with_borrow(|state| state.library)?;
   match native::call(library, name, arg.as_bytes()) {
      Ok(reply) => reply.and_then(|reply| String::from_utf8(reply).ok()),
      Err(err) => {
         kit::warn(&err);
         None
      },
   }
}

/// Says loudly, once a share, that viewers can see the DMs.
fn exposed() {
   if !STATE.with_borrow_mut(|state| std::mem::replace(&mut state.warned, true)) {
      notify(
         "Your DMs are NOT hidden",
         Some("Viewers can see them. Allow this plugin's native code, then share again"),
         true,
      );
   }
}

/// Passes on whether I share. The library acts before it returns.
fn tell() {
   let sharing = STATE.with_borrow(State::sharing);
   if !sharing {
      STATE.with_borrow_mut(|state| (state.told, state.warned, state.open) = (false, false, (None, 0)));
      call("share", "off");
      return;
   }
   match call("share", if Options::load().everything { "all" } else { "dms" }).as_deref() {
      Some("ok") => {
         if !STATE.with_borrow_mut(|state| std::mem::replace(&mut state.told, true)) {
            toast("Viewers can't see your DMs");
         }
      },
      _ => exposed(),
   }
}

fn send_dms() {
   let list = STATE.with_borrow(|state| state.dms.iter().map(u64::to_string).collect::<Vec<_>>().join("\n"));
   call("chats", &list);
}

async fn one(query: &str) -> Vec<u64> {
   let rows = sql(query.to_owned(), Vec::new()).await.map(|rows| rows.rows).unwrap_or_default();
   rows
      .into_iter()
      .filter_map(|row| match row.into_iter().next()? {
         Cell::Text(id) => id.parse().ok(),
         Cell::Integer(id) => u64::try_from(id).ok(),
         _ => None,
      })
      .collect()
}

async fn read_dms() {
   let found = one("SELECT json_extract(CAST(v AS TEXT), '$.id') FROM channels WHERE json_extract(CAST(v AS TEXT), '$.type') IN (1, 3)").await;
   STATE.with_borrow_mut(|state| state.dms.extend(found));
   send_dms();
}

/// The cache's word on the open chat, for the few without a message box. It
/// lags, so a server only counts once two looks agree.
async fn look() {
   let open = one("SELECT json_extract(CAST(v AS TEXT), '$.channel_id') FROM meta WHERE k = 'selected'").await.pop();
   let news = STATE.with_borrow_mut(|state| {
      let seen = if state.open.0 == open { state.open.1.saturating_add(1) } else { 1 };
      state.open = (open, seen);
      let dm = state.dms.contains(&open?);
      (seen == if dm { 1 } else { 2 }).then_some(dm)
   });
   if let Some(dm) = news {
      call("open", if dm { "dm" } else { "server" });
   }
}

/// Whether a stream key (`guild:<server>:<channel>:<user>` or
/// `call:<channel>:<user>`) is mine.
fn mine(key: &str) -> bool {
   key.rsplit(':').next().and_then(|user| user.parse().ok()).is_some_and(|user| current_user() == Some(user))
}

struct HideDmsWhileSharing;

#[sunbird_sdk::plugin(
   grants: [gateway, rewrite, native],
   platform: ["windows-x86_64"],
   settings: Options,
   description: "While you share your screen, viewers see a blur instead of your DMs. You still see them",
   version: "0.1.0",
   min_sunbird: "2026.12.19.2012",
   author: "high",
   warning: "Runs its own native code inside Discord to hide its window from screen captures",
   tags: Hook,
)]
impl Plugin for HideDmsWhileSharing {
   async fn init() -> Result<(), String> {
      let mut hooks = events::listen(&[
         (Hook::Voice.into(), "VOICE_STATE_UPDATE"),
         (Hook::Start.into(), "STREAM_CREATE"),
         (Hook::End.into(), "STREAM_DELETE"),
         (Hook::Channel.into(), "CHANNEL_CREATE"),
      ]);
      hooks.push(intercept(Hook::Message.into(), "MESSAGE_CREATE", events::ALL).map_err(|err| format!("{err:?}"))?);
      STATE.with_borrow_mut(|state| state.hooks = hooks);
      match native::load(ADDRESS.to_owned(), LIBRARY.trim().to_owned()).await {
         Ok(library) => STATE.with_borrow_mut(|state| state.library = Some(library)),
         Err(err) => kit::warn(&format!("not running: {err}")),
      }
      defer(0, 0);
      Ok(())
   }

   async fn deferred(_tag: Hook, _id: u64) {
      read_dms().await;
      loop {
         if STATE.with_borrow(State::sharing) {
            look().await;
            tell();
         }
         sleep(400).await;
      }
   }

   async fn gateway_event(tag: Hook, payload: &Payload) {
      let json = payload.json();
      let before = STATE.with_borrow(State::sharing);
      match tag {
         Hook::Voice if kit::id(&json, "user_id").is_some_and(|user| current_user() == Some(user)) => {
            let in_call = kit::id(&json, "channel_id").is_some();
            let flag = json.get("self_stream").and_then(|flag| flag.boolean()) == Some(true);
            STATE.with_borrow_mut(|state| {
               state.flag = in_call && flag;
               state.stream &= in_call;
            });
         },
         Hook::Start if kit::string(&json, "stream_key").is_some_and(|key| mine(&key)) => {
            STATE.with_borrow_mut(|state| state.stream = true);
         },
         Hook::End if kit::string(&json, "stream_key").is_some_and(|key| mine(&key)) => {
            STATE.with_borrow_mut(|state| (state.stream, state.flag) = (false, false));
         },
         Hook::Channel if matches!(kit::id(&json, "type"), Some(1 | 3)) => {
            if let Some(id) = kit::id(&json, "id") {
               STATE.with_borrow_mut(|state| state.dms.insert(id));
               send_dms();
            }
            return;
         },
         _ => return,
      }
      let now = STATE.with_borrow(State::sharing);
      if before != now {
         tell();
         if now {
            // Another account may be in front since.
            read_dms().await;
         }
      }
   }

   fn rewrite(_tag: Hook, payload: &Payload) -> Verdict {
      if STATE.with_borrow(State::sharing)
         && Options::load().quiet
         && kit::id(&payload.json(), "guild_id").is_none()
         && payload.author() != current_user()
         && let Some(message) = payload.message()
      {
         let _ = message.set_flags(message.flags() | MessageFlags::SUPPRESS_NOTIFICATIONS);
      }
      Verdict::Keep
   }
}
