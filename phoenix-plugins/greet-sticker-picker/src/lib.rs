//! Port of GreetStickerPicker by Ven.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/api_write.rs"]
mod api_write;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use serde_json::json;
use sunbird::plugin::{
   discord_write::WriteMethod,
   entities::Message,
   ui::{Action, add_message_action, toast},
};

/// The stickers of Discord's own Wave to say hi! button.
const WAVES: [u64; 5] =
   [749_054_660_769_218_631, 751_606_379_340_365_864, 754_108_890_559_283_200, 816_087_792_291_282_944, 819_128_604_311_027_752];

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

struct GreetStickerPicker;

#[sunbird_sdk::plugin(
   grants: [discord_write],
   description: "Answers a message with one of Discord's greeting stickers, from the message menu",
   version: "0.1.0",
   author: "Ven",
)]
impl Plugin for GreetStickerPicker {
   async fn init() -> Result<(), String> {
      let mut row = kit::row("Greet", "Sticker");
      row.children = (1..=WAVES.len()).map(|at| kit::choice(&format!("Greeting {at}"), None)).collect();
      ROW.set(Some(add_message_action(0, &row)?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      message.id().is_some() && message.channel().is_some()
   }

   async fn message_action(_tag: u32, child: Option<u32>, message: &Message) {
      let (Some(id), Some(channel)) = (message.id(), message.channel()) else { return };
      let Some(sticker) = child.and_then(|at| WAVES.get(at as usize)) else { return };
      let mut to = json!({ "channel_id": channel.to_string(), "message_id": id.to_string() });
      if let Some(server) = message.guild() {
         to["guild_id"] = json!(server.to_string());
      }
      let body = json!({ "sticker_ids": [sticker.to_string()], "message_reference": to });
      if let Err(err) = api_write::change(WriteMethod::Post, format!("/channels/{channel}/greet"), Some(body)).await {
         toast(&format!("Could not greet: {err}"));
      }
   }
}
