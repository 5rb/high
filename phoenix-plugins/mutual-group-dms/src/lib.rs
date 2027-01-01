//! Port of MutualGroupDMs by amia.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use exports::sunbird::plugin::ui_handler::Event;
use sunbird::plugin::{json::Value, types::Place, ui::{Mounted, ProfileTab, add_profile_tab, toast}};

thread_local! {
   static TAB: RefCell<Option<ProfileTab>> = const { RefCell::new(None) };
   static SHOWN: RefCell<Option<Mounted>> = const { RefCell::new(None) };
}

/// The groups among `channels` that `user` is in.
fn groups(channels: &Value, user: u64) -> Vec<String> {
   let mut found = Vec::new();
   for channel in channels.items() {
      let people = kit::items(&channel, "recipients");
      if channel.get("type").and_then(|kind| kind.integer()) != Some(3)
         || !people.iter().any(|person| kit::id(person, "id") == Some(user))
      {
         continue;
      }
      let name = kit::string(&channel, "name")
         .unwrap_or_else(|| people.iter().map(kit::name).collect::<Vec<_>>().join(", "));
      found.push(format!("{name} · {} members", people.len() + 1));
   }
   found
}

async fn show(user: u64) -> Result<(), String> {
   let channels = api::read("/users/@me/channels".to_owned()).await?;
   let root = kit::lines(&groups(&channels, user), "You share no group DMs")?;
   let mounted = TAB
      .with_borrow(|tab| tab.as_ref().map(|tab| tab.show(user, &root)))
      .ok_or("the tab is closed")?
      .map_err(|err| err.name().to_owned())?;
   SHOWN.set(Some(mounted));
   Ok(())
}

struct MutualGroupDms;

#[sunbird_sdk::plugin(
   grants: [discord_read],
   description: "Lists the group DMs you share with someone. On Desktop it is in the menu on their messages",
   version: "0.1.0",
   author: "amia",
)]
impl Plugin for MutualGroupDms {
   async fn init() -> Result<(), String> {
      TAB.set(Some(add_profile_tab(0, "Mutual Groups", 0)?));
      Ok(())
   }

   async fn ui_event(_tag: u32, event: Event, _place: Place) {
      if let Event::Opened(user) = event
         && let Err(err) = show(user).await
      {
         toast(&format!("Could not list groups: {err}"));
      }
   }
}
