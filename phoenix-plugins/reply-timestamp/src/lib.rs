//! Port of ReplyTimestamp by Kyuuhachi. The time stands by the replying
//! message's own, since plugins cannot draw on the quoted line.
#[path = "../../shared/events.rs"]
mod events;

use std::{cell::RefCell, collections::HashMap};

use sunbird::plugin::{
   discord::{Interceptor, Request, Route, observe},
   entities::{Body, Message},
   gateway::{Payload, Subscription},
   host::local_offset,
   ui::{Decorator, Piece, Rendered, decorate},
};
use sunbird_sdk::{Api, Decoration};

const DAY: u64 = 86_400_000;
/// Past this the oldest are forgotten all at once and learned again when read.
const MOST: usize = 20_000;

thread_local! {
   static HELD: RefCell<Option<(Decorator, Interceptor, Vec<Subscription>)>> = const { RefCell::new(None) };
   /// The message each reply answers.
   static REPLIES: RefCell<HashMap<u64, u64>> = RefCell::default();
}

fn learn(message: &Message) {
   let (Some(id), Some(to)) = (message.id(), message.reply_to()) else { return };
   let new = REPLIES.with_borrow_mut(|replies| {
      if replies.len() >= MOST {
         replies.clear();
      }
      replies.insert(id, to).is_none()
   });
   if new {
      HELD.with_borrow(|held| {
         if let Some((headers, ..)) = held {
            headers.invalidate(Some(id));
         }
      });
   }
}

/// When message `id` was sent, in local time, in milliseconds.
fn local(id: u64) -> u64 {
   let sent = (id >> 22) + 1_420_070_400_000;
   sent.saturating_add_signed(i64::from(local_offset(sent).unwrap_or(0)) * 1000)
}

/// Year, month and day of a day since 1970.
fn date(day: u64) -> (u64, u64, u64) {
   let z = day + 719_468;
   let (era, of_era) = (z / 146_097, z % 146_097);
   let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
   let of_year = of_era - (365 * year + year / 4 - year / 100);
   let shifted = (5 * of_year + 2) / 153;
   let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
   (year + era * 400 + u64::from(month <= 2), month, of_year - (153 * shifted + 2) / 5 + 1)
}

struct ReplyTimestamp;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_read],
   description: "Shows on a reply when the message it answers was sent",
   version: "0.1.0",
   author: "Kyuuhachi",
)]
impl Plugin for ReplyTimestamp {
   async fn init() -> Result<(), String> {
      let headers = decorate(0, Decoration::MessageHeader.name(), 0)?;
      let history = observe(0, &Route { method: None, endpoint: Api::Messages.into() });
      HELD.set(Some((headers, history, events::listen(&[(0, "MESSAGE_CREATE")]))));
      Ok(())
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      if let Some(message) = payload.message() {
         learn(&message);
      }
   }

   async fn discord_response(_tag: u32, _request: Request, _status: u16, body: &Body) {
      body.messages().iter().for_each(learn);
   }

   fn render(_tag: u32, id: u64) -> Option<Rendered> {
      let to = REPLIES.with_borrow(|replies| replies.get(&id).copied())?;
      let at = local(to);
      let mut text = format!(" ↩ {:02}:{:02}", at % DAY / 3_600_000, at % 3_600_000 / 60_000);
      if at / DAY != local(id) / DAY {
         let (year, month, day) = date(at / DAY);
         text = format!(" ↩ {year}-{month:02}-{day:02} {}", &text[" ↩ ".len()..]);
      }
      Some(Rendered { pieces: vec![Piece { text, color: None, icons: Vec::new() }], tint: None })
   }
}
