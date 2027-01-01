//! Port of PauseInvitesForever by Dolfies and amia.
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
   ui::{Action, Choice, MenuTarget, add_menu_action, choose, toast},
};

const PAUSED: &str = "INVITES_DISABLED";

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

async fn toggle(server: u64) -> Result<Option<&'static str>, String> {
   let path = format!("/guilds/{server}");
   let guild = api::read(path.clone()).await?;
   let mut features: Vec<String> = kit::items(&guild, "features").iter().filter_map(|item| item.text()).collect();
   let paused = features.iter().any(|name| name == PAUSED);
   let act = if paused { "Resume Invites" } else { "Pause Invites" };
   let question = format!("{act} for {}? This applies to everyone.", kit::string(&guild, "name").unwrap_or_default());
   let options: Vec<Choice> = vec![kit::choice(act, None), kit::choice("Cancel", None)];
   if choose(None, Some(question), options).await != Some(0) {
      return Ok(None);
   }
   if paused {
      features.retain(|name| name != PAUSED);
   } else {
      features.push(PAUSED.to_owned());
   }
   api_write::change(WriteMethod::Patch, path, Some(json!({ "features": features }))).await?;
   Ok(Some(if paused { "Invites work again" } else { "Invites are paused until you resume them" }))
}

struct PauseInvitesForever;

#[sunbird_sdk::plugin(
   grants: [discord_write],
   description: "Pauses a server's invites until you resume them, from the server's menu. Needs Manage Server",
   version: "0.1.0",
   author: "Dolfies, amia",
)]
impl Plugin for PauseInvitesForever {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_menu_action(0, MenuTarget::Guild, &kit::row("Pause Or Resume Invites", "Link"))?));
      Ok(())
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, _id: u64) -> bool {
      true
   }

   async fn menu_action(_tag: u32, _child: Option<u32>, _target: MenuTarget, id: u64) {
      match toggle(id).await {
         Ok(Some(done)) => toast(done),
         Ok(None) => {},
         Err(err) => toast(&format!("Could not change invites: {err}")),
      }
   }
}
