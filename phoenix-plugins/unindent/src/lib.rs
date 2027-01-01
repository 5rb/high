//! Port of Unindent by Ven.
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use exports::sunbird::plugin::{messages_handler::Verdict as Sent, rewrite_handler::Verdict};
use sunbird::plugin::{
   gateway::{Filter, Payload, Subscription},
   messages::{SendHook, hook_send},
   rewrite::{intercept, set_content},
   types::Place,
};

type Held = (SendHook, Vec<Subscription>);

thread_local! {
   static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

/// `text` with the indent every line of a code block shares taken off, None when nothing changes.
fn unindent(text: &str) -> Option<String> {
   if !text.contains("```") {
      return None;
   }
   let parts: Vec<&str> = text.split("```").collect();
   let last = parts.len() - 1;
   let new: Vec<String> = parts
      .iter()
      .enumerate()
      // Odd parts sit between fences; an odd last part was never closed.
      .map(|(at, part)| if at % 2 == 1 && at < last { block(part) } else { (*part).to_owned() })
      .collect();
   let new = new.join("```");
   (new != text).then_some(new)
}

fn block(code: &str) -> String {
   let code = code.replace('\t', "    ");
   let Some((first, body)) = code.split_once('\n') else { return code };
   let indent = body
      .lines()
      .filter(|line| !line.trim().is_empty())
      .map(|line| line.len() - line.trim_start_matches(' ').len())
      .min()
      .unwrap_or(0);
   let body: Vec<&str> = body.split('\n').map(|line| line.get(indent..).unwrap_or("")).collect();
   format!("{first}\n{}", body.join("\n"))
}

struct Unindent;

#[sunbird_sdk::plugin(
   grants: [rewrite, messages],
   description: "Trims the shared indent from code blocks you send and receive",
   version: "0.1.0",
   author: "Ven",
)]
impl Plugin for Unindent {
   async fn init() -> Result<(), String> {
      let all = Filter { channel: None, guild: None, author: None };
      let mut hooks = Vec::new();
      for event in ["MESSAGE_CREATE", "MESSAGE_UPDATE"] {
         match intercept(0, event, all) {
            Ok(held) => hooks.push(held),
            Err(err) => kit::warn(&format!("{event}: {err:?}")),
         }
      }
      HELD.set(Some((hook_send(0), hooks)));
      Ok(())
   }

   fn send(_tag: u32, text: String, _place: Place) -> Sent {
      unindent(&text).map_or(Sent::Keep, Sent::Replace)
   }

   fn rewrite(_tag: u32, payload: &Payload) -> Verdict {
      if let Some(text) = payload.content().and_then(|text| unindent(&text))
         && let Err(err) = set_content(payload, &text)
      {
         kit::warn(&format!("unindent: {err:?}"));
      }
      Verdict::Keep
   }
}
