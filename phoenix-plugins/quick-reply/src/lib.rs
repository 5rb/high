//! Port of QuickReply by fawn, Ven and pylix.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::{Cell, RefCell};

use exports::sunbird::plugin::ui_handler::Event;
use sunbird::plugin::{
   host::current_user,
   stores::{Cell as Field, sql},
   types::Place,
   ui::{Gesture, Mounted, Shortcut, add_shortcut, current_place, start_gesture},
};

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   ReplyOlder,
   ReplyNewer,
   EditOlder,
   EditNewer,
}

/// The message last picked, and the channel and kind it was picked for.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Picked {
   channel: u64,
   mine:    bool,
   message: u64,
}

thread_local! {
   static KEYS: RefCell<Vec<Mounted>> = const { RefCell::new(Vec::new()) };
   static PICKED: Cell<Option<Picked>> = const { Cell::new(None) };
}

/// The message after `from` going `older` or newer in `messages`, newest first.
fn step(messages: &[u64], from: Option<u64>, older: bool) -> Option<u64> {
   let Some(from) = from else { return messages.first().copied().filter(|_| older) };
   if older {
      messages.iter().copied().find(|&id| id < from)
   } else {
      messages.iter().copied().rev().find(|&id| id > from)
   }
}

async fn messages(channel: u64, me: u64, mine: bool) -> Result<Vec<u64>, String> {
   let same = if mine { "=" } else { "<>" };
   let query = format!(
      "SELECT substr(k, 22) FROM messages WHERE k GLOB ? || ':*' AND \
       json_extract(CAST(v AS TEXT), '$.author.id') {same} ? ORDER BY k DESC LIMIT 100"
   );
   let rows = sql(query, vec![format!("{channel:020}"), me.to_string()]).await?;
   Ok(rows
      .rows
      .into_iter()
      .filter_map(|row| match row.into_iter().next()? {
         Field::Text(id) => id.parse().ok(),
         _ => None,
      })
      .collect())
}

struct QuickReply;

#[sunbird_sdk::plugin(
   grants: [gateway],
   platform: "desktop",
   description: "Ctrl+Up and Ctrl+Down pick a message to reply to, with Shift they pick one of yours to edit",
   version: "0.1.0",
   author: "fawn, Ven, pylix",
   tags: Hook,
)]
impl Plugin for QuickReply {
   async fn init() -> Result<(), String> {
      let mut keys = Vec::new();
      for (tag, key, shift) in [
         (Hook::ReplyOlder, "up", false),
         (Hook::ReplyNewer, "down", false),
         (Hook::EditOlder, "up", true),
         (Hook::EditNewer, "down", true),
      ] {
         keys.push(add_shortcut(tag.into(), &Shortcut { key: key.to_owned(), ctrl: true, shift, alt: false })?);
      }
      KEYS.set(keys);
      Ok(())
   }

   async fn ui_event(tag: Hook, event: Event, _place: Place) {
      let (Some(channel), Some(me), true) = (current_place().channel, current_user(), matches!(event, Event::Press))
      else {
         return;
      };
      let mine = matches!(tag, Hook::EditOlder | Hook::EditNewer);
      let older = matches!(tag, Hook::ReplyOlder | Hook::EditOlder);
      let list = match messages(channel, me, mine).await {
         Ok(list) => list,
         Err(err) => return kit::warn(&format!("finding messages: {err}")),
      };
      let from = PICKED.get().filter(|picked| picked.channel == channel && picked.mine == mine).map(|picked| picked.message);
      let Some(message) = step(&list, from, older) else { return };
      let gesture = if mine { Gesture::Edit } else { Gesture::Reply };
      match start_gesture(message, gesture) {
         Ok(()) => PICKED.set(Some(Picked { channel, mine, message })),
         Err(err) => kit::warn(&format!("picking a message: {}", err.name())),
      }
   }
}
