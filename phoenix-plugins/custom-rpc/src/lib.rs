//! Port of CustomRPC by captain, AutumnVN and nin0dev.
#[path = "../../shared/presence.rs"]
mod presence;

use std::cell::RefCell;

use exports::sunbird::plugin::gateway_send_handler::Verdict;
use serde_json::json;
use sunbird::plugin::{
   gateway_send::{SendHook, intercept},
   host::now,
};
use sunbird_sdk::SendOp;

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum Kind {
   #[choice(value = "playing", label = "Playing")]
   Playing,
   #[choice(value = "listening", label = "Listening to")]
   Listening,
   #[choice(value = "watching", label = "Watching")]
   Watching,
   #[choice(value = "competing", label = "Competing in")]
   Competing,
}

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "name", title = "Name", description = "What you are doing. Empty shows nothing", default = "")]
   name:    String,
   #[setting(key = "kind", title = "Type", default = Kind::Playing)]
   kind:    Kind,
   #[setting(key = "details", title = "First line", default = "")]
   details: String,
   #[setting(key = "state", title = "Second line", default = "")]
   state:   String,
   #[setting(key = "app", title = "Application ID", description = "From Discord's developer portal, needed for pictures", default = "")]
   app:     String,
   #[setting(key = "large", title = "Large picture's asset ID", default = "")]
   large:   String,
   #[setting(key = "small", title = "Small picture's asset ID", default = "")]
   small:   String,
   #[setting(key = "time", title = "Show time since Discord started", default = false)]
   time:    bool,
}

thread_local! {
   static HELD: RefCell<Option<(SendHook, u64)>> = const { RefCell::new(None) };
}

fn activity(options: &Options, started: u64) -> Option<serde_json::Value> {
   let set = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
   let digits = |text: &str| set(text).filter(|text| text.bytes().all(|byte| byte.is_ascii_digit()));
   let kind = match options.kind {
      Kind::Playing => 0,
      Kind::Listening => 2,
      Kind::Watching => 3,
      Kind::Competing => 5,
   };
   let mut activity = json!({ "name": set(&options.name)?, "type": kind, "flags": 1 });
   for (key, text) in [("details", &options.details), ("state", &options.state)] {
      if let Some(text) = set(text) {
         activity[key] = json!(text);
      }
   }
   if options.time {
      activity["timestamps"] = json!({ "start": started });
   }
   if let Some(app) = digits(&options.app) {
      activity["application_id"] = json!(app);
      let mut assets = json!({});
      for (key, id) in [("large_image", &options.large), ("small_image", &options.small)] {
         if let Some(id) = digits(id) {
            assets[key] = json!(id);
         }
      }
      activity["assets"] = assets;
   }
   Some(activity)
}

struct CustomRpc;

#[sunbird_sdk::plugin(
   grants: [gateway_send],
   settings: Options,
   description: "Shows an activity you write yourself on your profile. Changes show the next time your status updates, so switch it once",
   version: "0.1.0",
   author: "captain, AutumnVN, nin0dev, c0nnorgg",
)]
impl Plugin for CustomRpc {
   async fn init() -> Result<(), String> {
      let hook = intercept(0, SendOp::PresenceUpdate.op()).map_err(|err| format!("{err:?}"))?;
      HELD.set(Some((hook, now())));
      Ok(())
   }

   fn gateway_send(_tag: u32, _op: u32, d: String) -> Verdict {
      let started = HELD.with_borrow(|held| held.as_ref().map_or(0, |(_, started)| *started));
      let Some(activity) = activity(&Options::load(), started) else { return Verdict::Keep };
      let changed = presence::edit(&d, |fields| {
         if let Some(activities) = fields.get_mut("activities").and_then(|list| list.as_array_mut()) {
            activities.push(activity);
         }
      });
      changed.map_or(Verdict::Keep, Verdict::Replace)
   }
}
