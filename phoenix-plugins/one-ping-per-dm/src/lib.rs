//! Port of OnePingPerDM by ProffDea. Messages after the first unread one of a
//! DM reach Discord marked as silent, as if sent with @silent.
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::HashSet};

use exports::sunbird::plugin::rewrite_handler::Verdict;
use sunbird::plugin::{
   entities::MessageFlags,
   gateway::{Filter, Payload, Subscription, subscribe},
   host::{current_user, defer, sleep},
   rewrite::intercept,
   ui::current_place,
};

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum Which {
   #[choice(value = "both_dms", label = "Both")]
   Both,
   #[choice(value = "user_dm", label = "User DMs")]
   User,
   #[choice(value = "group_dm", label = "Group DMs")]
   Group,
}

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "channelToAffect", title = "Which DMs", default = Which::Both)]
   which:    Which,
   #[setting(key = "allowMentions", title = "Still ping for @mentions of you", default = false)]
   mentions: bool,
   #[setting(key = "allowEveryone", title = "Still ping for @everyone and @here", default = false)]
   everyone: bool,
}

thread_local! {
   static HELD: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   /// DMs that pinged and were not read since.
   static UNREAD: RefCell<HashSet<u64>> = RefCell::default();
}

struct OnePingPerDm;

#[sunbird_sdk::plugin(
   grants: [rewrite],
   settings: Options,
   description: "Pings once per DM until you read it. The messages after show as silent ones",
   version: "0.1.0",
   author: "ProffDea",
)]
impl Plugin for OnePingPerDm {
   async fn init() -> Result<(), String> {
      let all = Filter { channel: None, guild: None, author: None };
      let mut held = vec![intercept(0, "MESSAGE_CREATE", all).map_err(|err| format!("{err:?}"))?];
      // Read on another device. Without it, opening the DM here still counts.
      held.extend(subscribe(0, "MESSAGE_ACK", all).ok());
      HELD.set(held);
      defer(0, 0);
      Ok(())
   }

   async fn deferred(_tag: u32, _id: u64) {
      loop {
         sleep(1000).await;
         if let Some(open) = current_place().channel {
            UNREAD.with_borrow_mut(|unread| unread.remove(&open));
         }
      }
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      if let Some(channel) = payload.channel().or_else(|| kit::id(&payload.json(), "channel_id")) {
         UNREAD.with_borrow_mut(|unread| unread.remove(&channel));
      }
   }

   fn rewrite(_tag: u32, payload: &Payload) -> Verdict {
      let json = payload.json();
      let (None, Some(channel), Some(message)) = (kit::id(&json, "guild_id"), payload.channel(), payload.message()) else {
         return Verdict::Keep;
      };
      let me = current_user();
      if payload.author() == me || current_place().channel == Some(channel) {
         UNREAD.with_borrow_mut(|unread| unread.remove(&channel));
         return Verdict::Keep;
      }
      let options = Options::load();
      // 1 is a DM and 3 a group DM.
      let group = kit::id(&json, "channel_type") == Some(3);
      let affected = match options.which {
         Which::Both => true,
         Which::User => !group,
         Which::Group => group,
      };
      let mentions_me = || kit::items(&json, "mentions").iter().any(|user| kit::id(user, "id") == me);
      let everyone = || json.get("mention_everyone").and_then(|flag| flag.boolean()) == Some(true);
      if !affected || options.mentions && mentions_me() || options.everyone && everyone() {
         return Verdict::Keep;
      }
      if !UNREAD.with_borrow_mut(|unread| unread.insert(channel)) {
         let _ = message.set_flags(message.flags() | MessageFlags::SUPPRESS_NOTIFICATIONS);
      }
      Verdict::Keep
   }
}
