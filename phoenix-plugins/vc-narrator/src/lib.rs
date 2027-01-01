//! Port of VcNarrator by Ven. Windows' own speech says it, through `native/`.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;
mod phrase;
#[path = "../../shared/voice.rs"]
mod voice;

use std::cell::{Cell, RefCell};

use sunbird::plugin::{
   gateway::{Payload, Subscription},
   host::current_user,
   json::Value as Json,
   native,
   stores::{Cell as Stored, sql},
};

/// `dist/vc-narrator.dll`, which high-setup puts beside the plugin. The host
/// only goes to the address when that file is missing, and nothing answers there.
const LIBRARY: &str = include_str!("../native.sha256");
const ADDRESS: &str = "https://high.invalid/vc-narrator.dll";

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "volume", title = "Volume (0 to 100)", default = 100.0)]
   volume:   f64,
   #[setting(key = "rate", title = "Speed (0.3 to 3)", default = 1.0)]
   rate:     f64,
   #[setting(key = "sayOwnName", title = "Say your own name", default = false)]
   own:      bool,
   #[setting(key = "latinOnly", title = "Leave out letters that are not Latin", description = "For a voice that cannot read them", default = false)]
   latin:    bool,
   #[setting(key = "joinMessage", title = "Join", description = "{{USER}} and {{CHANNEL}} are filled in. Empty says nothing", default = "{{USER}} joined")]
   join:     String,
   #[setting(key = "leaveMessage", title = "Leave", default = "{{USER}} left")]
   leave:    String,
   #[setting(key = "moveMessage", title = "Move", default = "{{USER}} moved to {{CHANNEL}}")]
   moved:    String,
   #[setting(key = "muteMessage", title = "You mute", default = "{{USER}} muted")]
   mute:     String,
   #[setting(key = "unmuteMessage", title = "You unmute", default = "{{USER}} unmuted")]
   unmute:   String,
   #[setting(key = "deafenMessage", title = "You deafen", default = "{{USER}} deafened")]
   deafen:   String,
   #[setting(key = "undeafenMessage", title = "You undeafen", default = "{{USER}} undeafened")]
   undeafen: String,
}

thread_local! {
   static LOADED: Cell<Option<u32>> = const { Cell::new(None) };
   static HELD: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   static CALLS: RefCell<voice::Calls> = RefCell::default();
   /// Whether you muted and deafened yourself.
   static SELF: Cell<Option<(bool, bool)>> = const { Cell::new(None) };
}

fn say(options: &Options, text: &str) {
   let Some(library) = LOADED.get().filter(|_| !text.is_empty()) else { return };
   let line = format!("{} {}\n{text}", options.volume.clamp(0.0, 100.0) as u32, options.rate.clamp(0.3, 3.0));
   if let Err(err) = native::call(library, "speak", line.as_bytes()) {
      kit::warn(&err);
   }
}

async fn channel_name(channel: u64) -> String {
   let query = "SELECT json_extract(CAST(v AS TEXT), '$.name') FROM channels WHERE k LIKE ? LIMIT 1";
   let rows = sql(query.to_owned(), vec![format!("%:{channel:020}")]).await.ok();
   match rows.and_then(|rows| rows.rows.into_iter().next()?.into_iter().next()) {
      Some(Stored::Text(name)) => name,
      _ => String::new(),
   }
}

/// The name in the event itself, which has it even for people Discord never cached.
fn told_name(json: &Json, user: u64) -> Option<String> {
   let member = json.get("member")?;
   (kit::id(json, "user_id")? == user).then_some(())?;
   kit::string(&member, "nick").or_else(|| Some(kit::name(&member.get("user")?)))
}

struct VcNarrator;

#[sunbird_sdk::plugin(
   grants: [gateway, native],
   platform: ["windows-x86_64"],
   settings: Options,
   description: "Says who joins, leaves or moves in your voice channel, with Windows' own voice",
   version: "0.1.0",
   min_sunbird: "2026.12.19.2012",
   author: "Ven",
   warning: "Runs its own native code inside Discord to speak",
)]
impl Plugin for VcNarrator {
   async fn init() -> Result<(), String> {
      HELD.set(voice::watch(0)?);
      match native::load(ADDRESS.to_owned(), LIBRARY.trim().to_owned()).await {
         Ok(library) => LOADED.set(Some(library)),
         Err(err) => kit::warn(&format!("not running: {err}")),
      }
      Ok(())
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      let Some(me) = current_user() else { return };
      let options = Options::load();
      let mine = |calls: &voice::Calls| calls.get(me).map(|call| call.channel);
      let (before, changes, after) = CALLS.with_borrow_mut(|calls| (mine(calls), calls.apply(payload), mine(calls)));
      // Logging in tells of everyone at once.
      let live = payload.event().starts_with("VOICE_STATE_UPDATE");
      let json = payload.json();

      let flag = |key: &str| json.get(key).and_then(|flag| flag.boolean()) == Some(true);
      if kit::id(&json, "user_id") == Some(me) {
         let now = after.map(|_| (flag("self_mute"), flag("self_deaf")));
         if let (Some((mute, deaf)), Some((muted, deafened)), true) = (SELF.replace(now), now, before == after) {
            let template = match (deaf != deafened, mute != muted) {
               (true, _) => Some(if deafened { &options.deafen } else { &options.undeafen }),
               (false, true) => Some(if muted { &options.mute } else { &options.unmute }),
               _ => None,
            };
            if let Some(template) = template {
               say(&options, &phrase::fill(template, "", "", options.latin));
            }
         }
      }
      if !live {
         return;
      }
      for change in changes {
         let mine_now = change.user == me;
         let from = change.before.map(|call| call.channel);
         let to = change.after.map(|call| call.channel);
         let Some((kind, channel)) = phrase::moved(from, to, after, mine_now) else { continue };
         let template = match kind {
            "join" => &options.join,
            "leave" => &options.leave,
            _ => &options.moved,
         };
         let user = match told_name(&json, change.user) {
            _ if mine_now && !options.own => String::new(),
            Some(name) => name,
            None => events::user_name(change.user).await.unwrap_or_else(|| "Someone".to_owned()),
         };
         say(&options, &phrase::fill(template, &user, &channel_name(channel).await, options.latin));
      }
   }
}
