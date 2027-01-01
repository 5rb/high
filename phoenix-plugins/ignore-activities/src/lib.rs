//! Port of IgnoreActivities by Nuckyz and Kylie. Matches by name: the host doesn't list games.
#[path = "../../shared/presence.rs"]
mod presence;

use std::cell::RefCell;

use exports::sunbird::plugin::gateway_send_handler::Verdict;
use sunbird::plugin::gateway_send::{SendHook, intercept};
use sunbird_sdk::SendOp;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "names", title = "Activities", description = "One name per line, as Discord shows it", multiline, default = "")]
   names:     String,
   #[setting(key = "only", title = "Show only these", description = "Hide everything that is not on the list instead", default = false)]
   only:      bool,
   #[setting(key = "playing", title = "Hide all games", default = false)]
   playing:   bool,
   #[setting(key = "listening", title = "Hide everything you listen to", default = false)]
   listening: bool,
   #[setting(key = "watching", title = "Hide everything you watch", default = false)]
   watching:  bool,
}

/// A custom status is an activity too, and always stays.
const CUSTOM: u64 = 4;

fn hidden(options: &Options, name: &str, kind: u64) -> bool {
   if kind == CUSTOM {
      return false;
   }
   let listed =
      options.names.lines().map(str::trim).any(|line| !line.is_empty() && line.to_lowercase() == name.to_lowercase());
   listed != options.only
      || kind == 0 && options.playing
      || kind == 2 && options.listening
      || kind == 3 && options.watching
}

thread_local! {
   static HOOK: RefCell<Option<SendHook>> = const { RefCell::new(None) };
}

struct IgnoreActivities;

#[sunbird_sdk::plugin(
   grants: [gateway_send],
   settings: Options,
   description: "Keeps the games and apps you list off your profile. Changes show the next time your status updates",
   version: "0.1.0",
   author: "Nuckyz, Kylie",
)]
impl Plugin for IgnoreActivities {
   async fn init() -> Result<(), String> {
      HOOK.set(Some(intercept(0, SendOp::PresenceUpdate.op()).map_err(|err| format!("{err:?}"))?));
      Ok(())
   }

   fn gateway_send(_tag: u32, _op: u32, d: String) -> Verdict {
      let options = Options::load();
      let changed = presence::edit(&d, |fields| {
         if let Some(activities) = fields.get_mut("activities").and_then(|list| list.as_array_mut()) {
            activities.retain(|activity| {
               let kind = activity.get("type").and_then(serde_json::Value::as_u64).unwrap_or(0);
               !hidden(&options, presence::text(activity, "name"), kind)
            });
         }
      });
      changed.map_or(Verdict::Keep, Verdict::Replace)
   }
}
