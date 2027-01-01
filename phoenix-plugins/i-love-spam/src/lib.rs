//! Port of iLoveSpam by botato and Nyako. Discord hides messages whose author
//! carries the "likely spammer" flag, so messages reach it without that flag.
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use exports::sunbird::plugin::rewrite_handler::Verdict;
use sunbird::plugin::{
   discord::{Interceptor, Request, Response, Route},
   discord_write::intercept_responses,
   entities::Body,
   gateway::{Filter, Payload, Subscription},
   json::Value,
   rewrite::intercept,
};
use sunbird_sdk::Api;

const SPAMMER: u64 = 1 << 20;

thread_local! {
   static HELD: RefCell<Option<(Vec<Subscription>, Interceptor)>> = const { RefCell::new(None) };
}

/// Clears the flag on the author of `message` and of what it replies to.
fn clear(message: &Value) {
   if let Some(author) = message.get("author") {
      for key in ["flags", "public_flags"] {
         if let Some(flags) = kit::id(&author, key).filter(|flags| flags & SPAMMER != 0) {
            author.set(key, &(flags & !SPAMMER).to_string());
         }
      }
   }
   if let Some(replied) = message.get("referenced_message") {
      clear(&replied);
   }
}

struct ILoveSpam;

#[sunbird_sdk::plugin(
   grants: [rewrite, discord_write],
   description: "Does not hide messages from people Discord calls likely spammers",
   version: "0.1.0",
   author: "botato, Nyako",
)]
impl Plugin for ILoveSpam {
   async fn init() -> Result<(), String> {
      let all = Filter { channel: None, guild: None, author: None };
      let events = ["MESSAGE_CREATE", "MESSAGE_UPDATE"]
         .into_iter()
         .map(|event| intercept(0, event, all).map_err(|err| format!("{event}: {err:?}")))
         .collect::<Result<_, _>>()?;
      let history = intercept_responses(0, &Route { method: None, endpoint: Api::Messages.into() });
      HELD.set(Some((events, history)));
      Ok(())
   }

   fn rewrite(_tag: u32, payload: &Payload) -> Verdict {
      clear(&payload.json());
      Verdict::Keep
   }

   async fn discord_rewrite_response(_tag: u32, _request: Request, status: u16, body: &Body) -> Option<Response> {
      if (200..300).contains(&status)
         && let Some(json) = body.json()
      {
         json.items().iter().for_each(clear);
      }
      None
   }
}
