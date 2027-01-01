//! Port of AutoDNDWhilePlaying by thororen. Changes the status Discord sends, not the one saved in
//! your account, so it ends with the game.
#[path = "../../shared/presence.rs"]
mod presence;

use std::cell::RefCell;

use exports::sunbird::plugin::gateway_send_handler::Verdict;
use sunbird::plugin::gateway_send::{SendHook, intercept};
use sunbird_sdk::SendOp;

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum Status {
   #[choice(value = "online", label = "Online")]
   Online,
   #[choice(value = "idle", label = "Idle")]
   Idle,
   #[choice(value = "dnd", label = "Do Not Disturb")]
   Dnd,
   #[choice(value = "invisible", label = "Invisible")]
   Invisible,
}

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "status", title = "Status while playing", default = Status::Dnd)]
   status:    Status,
   #[setting(key = "invisible", title = "Leave Invisible alone", default = true)]
   invisible: bool,
}

thread_local! {
   static HOOK: RefCell<Option<SendHook>> = const { RefCell::new(None) };
}

struct AutoDndWhilePlaying;

#[sunbird_sdk::plugin(
   grants: [gateway_send],
   settings: Options,
   description: "Shows you as Do Not Disturb, or another status, to others while you play a game",
   version: "0.1.0",
   author: "thororen",
)]
impl Plugin for AutoDndWhilePlaying {
   async fn init() -> Result<(), String> {
      HOOK.set(Some(intercept(0, SendOp::PresenceUpdate.op()).map_err(|err| format!("{err:?}"))?));
      Ok(())
   }

   fn gateway_send(_tag: u32, _op: u32, d: String) -> Verdict {
      let options = Options::load();
      let status = match options.status {
         Status::Online => "online",
         Status::Idle => "idle",
         Status::Dnd => "dnd",
         Status::Invisible => "invisible",
      };
      let changed = presence::edit(&d, |fields| {
         let playing = fields["activities"]
            .as_array()
            .is_some_and(|list| list.iter().any(|activity| activity.get("type").and_then(serde_json::Value::as_u64) == Some(0)));
         let unseen = fields.get("status").and_then(|status| status.as_str()) == Some("invisible");
         if playing && !(unseen && options.invisible) {
            fields.insert("status".to_owned(), status.into());
         }
      });
      changed.map_or(Verdict::Keep, Verdict::Replace)
   }
}
