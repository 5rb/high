//! Port of HomeTyping: tells you who types to you in a DM you don't have open.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::HashMap};

use sunbird::plugin::{
   gateway::{Payload, Subscription},
   host::{current_user, now},
   ui::{current_place, notify},
};

/// Discord repeats the event every ten seconds or so while someone types.
const QUIET: u64 = 60_000;

thread_local! {
   static HOOKS: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   static TOLD: RefCell<HashMap<(u64, u64), u64>> = RefCell::default();
}

struct HomeTyping;

#[sunbird_sdk::plugin(
   grants: [gateway],
   description: "Tells you when someone starts typing to you in a DM or group you don't have open",
   version: "0.1.0",
   author: "Samwich, viciouscal",
)]
impl Plugin for HomeTyping {
   async fn init() -> Result<(), String> {
      HOOKS.set(events::listen(&[(0, "TYPING_START")]));
      Ok(())
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      let json = payload.json();
      let (Some(channel), Some(user)) = (kit::id(&json, "channel_id"), kit::id(&json, "user_id")) else { return };
      if kit::id(&json, "guild_id").is_some()
         || current_user() == Some(user)
         || current_place().channel == Some(channel)
      {
         return;
      }
      let time = now();
      let told = TOLD.with_borrow_mut(|told| {
         told.retain(|_, at| time.saturating_sub(*at) < QUIET);
         told.insert((channel, user), time).is_some()
      });
      if !told {
         let name = events::user_name(user).await.unwrap_or_else(|| "Someone".to_owned());
         notify(&format!("{name} is typing…"), None, false);
      }
   }
}
