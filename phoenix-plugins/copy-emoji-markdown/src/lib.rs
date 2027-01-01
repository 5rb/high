//! Port of CopyEmojiMarkdown by HappyEnderman and Vishnya. The original's row is on an
//! emoji, this one is on the message and copies every custom emoji in it.
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use sunbird::plugin::{entities::Message, ui::{Action, add_message_action, copy, toast}};

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

fn markdown(message: &Message) -> String {
   let emojis = kit::emojis(&message.content().unwrap_or_default());
   let written: Vec<String> = emojis
      .iter()
      .map(|emoji| format!("<{}:{}:{}>", if emoji.animated { "a" } else { "" }, emoji.name, emoji.id))
      .collect();
   written.join(" ")
}

struct CopyEmojiMarkdown;

#[sunbird_sdk::plugin(
   grants: [],
   description: "Copies a message's custom emojis as markdown, from the message menu",
   version: "0.1.0",
   author: "HappyEnderman, Vishnya",
)]
impl Plugin for CopyEmojiMarkdown {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Copy Emoji Markdown", "Copy"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      !markdown(message).is_empty()
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      copy(&markdown(message));
      toast("Copied");
   }
}
