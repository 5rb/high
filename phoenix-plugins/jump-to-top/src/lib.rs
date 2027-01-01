//! Port of JumpToTop. Discord loads the oldest messages for a link to message 0.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use sunbird::plugin::ui::{Action, MenuTarget, add_menu_action, open_url, toast};

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

async fn jump(channel: u64) -> Result<(), String> {
   let server = kit::id(&api::read(format!("/channels/{channel}")).await?, "guild_id");
   let place = server.map_or_else(|| "@me".to_owned(), |id| id.to_string());
   open_url(&format!("https://discord.com/channels/{place}/{channel}/0")).map_err(|err| err.name().to_owned())
}

struct JumpToTop;

#[sunbird_sdk::plugin(
   grants: [discord_read],
   description: "Jumps to the first message of a channel, from the channel's menu",
   version: "0.1.0",
   author: "Kaerion",
)]
impl Plugin for JumpToTop {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_menu_action(0, MenuTarget::Channel, &kit::row("Jump To First Message", "ArrowUp"))?));
      Ok(())
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, _id: u64) -> bool {
      true
   }

   async fn menu_action(_tag: u32, _child: Option<u32>, _target: MenuTarget, id: u64) {
      if let Err(err) = jump(id).await {
         toast(&format!("Could not jump: {err}"));
      }
   }
}
