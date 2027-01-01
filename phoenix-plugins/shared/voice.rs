//! Who is in which voice channel, kept from gateway events. Each plugin
//! includes this file, since the bindings it uses are generated per plugin.

#![allow(dead_code, reason = "no plugin uses all of it")]

use std::collections::HashMap;

use crate::sunbird::plugin::{
   gateway::{
      Filter,
      Payload,
      Subscription,
      subscribe,
   },
   json::{
      Kind,
      Value,
   },
   log::{
      Level,
      write,
   },
};
use sunbird_sdk::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
   /// None in a DM call.
   pub guild:   Option<u64>,
   pub channel: u64,
   /// Muted or deafened by a moderator, not by the person.
   pub mute:    bool,
   pub deaf:    bool,
}

/// One person's voice state before and after an event.
#[derive(Clone, Copy, Debug)]
pub struct Change {
   pub user:   u64,
   pub before: Option<Call>,
   pub after:  Option<Call>,
}

#[derive(Default)]
pub struct Calls(HashMap<u64, Call>);

const EVENTS: [Event; 6] = [
   Event::VoiceStateUpdate,
   Event::VoiceStateUpdateBatch,
   Event::ReadySupplemental,
   Event::GuildCreate,
   Event::GuildDelete,
   Event::PassiveUpdateV2,
];

/// Subscribes to every event that carries voice states. Only the first is
/// required, since some builds lack the others.
pub fn watch(tag: u32) -> Result<Vec<Subscription>, String> {
   let all = Filter {
      channel: None,
      guild:   None,
      author:  None,
   };
   let mut held = Vec::new();
   for event in EVENTS {
      match subscribe(tag, event.name(), all) {
         Ok(subscription) => held.push(subscription),
         Err(err) if event == Event::VoiceStateUpdate => {
            return Err(format!("voice states are not available: {err:?}"));
         },
         Err(err) => write(
            Level::Warn,
            &format!("{} is not tracked: {err:?}", event.name()),
         ),
      }
   }
   Ok(held)
}

fn id(json: &Value, key: &str) -> Option<u64> {
   json.get(key)?.unsigned()
}

fn flag(json: &Value, key: &str) -> bool {
   json.get(key).and_then(|flag| flag.boolean()) == Some(true)
}

impl Calls {
   pub fn get(&self, user: u64) -> Option<Call> {
      self.0.get(&user).copied()
   }

   pub fn in_channel(&self, channel: u64) -> Vec<u64> {
      let mut users = self
         .0
         .iter()
         .filter(|(_, call)| call.channel == channel)
         .map(|(&user, _)| user)
         .collect::<Vec<_>>();
      users.sort_unstable();
      users
   }

   /// Applies an event from [`watch`] and returns what it changed.
   pub fn apply(&mut self, payload: &Payload) -> Vec<Change> {
      let json = payload.json();
      let mut changes = Vec::new();
      let event = payload.event();
      if event == Event::GuildDelete.name() {
         // An outage marks a server unavailable while its calls go on.
         if !flag(&json, "unavailable")
            && let Some(guild) = id(&json, "id")
         {
            self.end(&mut changes, |call| call.guild == Some(guild));
         }
      } else if event == Event::PassiveUpdateV2.name() {
         self.passive(&json, &mut changes);
      } else {
         let old = (event == Event::ReadySupplemental.name()).then(|| self.0.clone());
         if old.is_some() {
            // Every server's calls as of login, so it replaces the old ones.
            self.0.retain(|_, call| call.guild.is_none());
         }
         self.read(&json, None, &mut changes);
         if let Some(old) = old {
            // Compared with before the reconnect, so staying put is no change.
            changes = old
               .keys()
               .chain(self.0.keys().filter(|user| !old.contains_key(user)))
               .map(|&user| Change {
                  user,
                  before: old.get(&user).copied(),
                  after: self.get(user),
               })
               .filter(|change| change.before != change.after)
               .collect();
         }
      }
      changes
   }

   fn passive(&mut self, json: &Value, changes: &mut Vec<Change>) {
      let Some(guild) = id(json, "guild_id") else {
         return;
      };
      let list = |key: &str| json.get(key).map(|list| list.items()).unwrap_or_default();
      for state in list("updated_voice_states") {
         self.state(&state, Some(guild), changes);
      }
      for user in list("removed_voice_states") {
         if let Some(user) = user.unsigned()
            && self.get(user).is_some_and(|call| call.guild == Some(guild))
         {
            self.set(user, None, changes);
         }
      }
   }

   fn read(&mut self, json: &Value, guild: Option<u64>, changes: &mut Vec<Change>) {
      match json.kind() {
         Kind::Array => {
            for item in json.items() {
               self.read(&item, guild, changes);
            }
         },
         Kind::Object => {
            let guild = id(json, "guild_id").or_else(|| id(json, "id")).or(guild);
            self.state(json, guild, changes);
            if let Some(states) = json.get("voice_states") {
               self.read(&states, guild, changes);
            }
            if let Some(guilds) = json.get("guilds") {
               self.read(&guilds, None, changes);
            }
         },
         _ => {},
      }
   }

   fn state(&mut self, json: &Value, guild: Option<u64>, changes: &mut Vec<Change>) {
      let Some(user) = id(json, "user_id") else {
         return;
      };
      let call = id(json, "channel_id").map(|channel| Call {
         guild,
         channel,
         mute: flag(json, "mute"),
         deaf: flag(json, "deaf"),
      });
      self.set(user, call, changes);
   }

   fn set(&mut self, user: u64, after: Option<Call>, changes: &mut Vec<Change>) {
      let before = match after {
         Some(call) => self.0.insert(user, call),
         None => self.0.remove(&user),
      };
      if before != after {
         changes.push(Change {
            user,
            before,
            after,
         });
      }
   }

   fn end(&mut self, changes: &mut Vec<Change>, ended: impl Fn(&Call) -> bool) {
      let gone = self
         .0
         .iter()
         .filter(|(_, call)| ended(call))
         .map(|(&user, _)| user)
         .collect::<Vec<_>>();
      for user in gone {
         self.set(user, None, changes);
      }
   }
}
