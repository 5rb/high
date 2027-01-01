//! Port of VoiceDownload by puv.
#[path = "../../shared/download.rs"]
mod download;
#[path = "../../shared/kit.rs"]
mod kit;
#[path = "../../shared/save.rs"]
mod save;

use std::cell::RefCell;

use sunbird::plugin::{entities::{Message, MessageFlags}, ui::{Action, add_message_action}};

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

struct VoiceDownload;

#[sunbird_sdk::plugin(
   grants: [http, files],
   platform: "desktop",
   description: "Saves a voice message to your computer, from the message menu",
   version: "0.1.0",
   author: "puv",
)]
impl Plugin for VoiceDownload {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Download Voice Message", "Download"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      message.flags().contains(MessageFlags::IS_VOICE_MESSAGE)
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      if let Some(file) = download::files(message).pop() {
         save::save(&file.url, format!("voice-message-{}.ogg", message.id().unwrap_or_default())).await;
      }
   }
}
