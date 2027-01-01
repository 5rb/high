//! Port of ShowConnections by TheKodeToad.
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

fn line(account: &Value) -> Option<String> {
   let (kind, name, id) = (kit::string(account, "type")?, kit::string(account, "name")?, kit::string(account, "id")?);
   let link = match kind.as_str() {
      "github" => format!("https://github.com/{name}"),
      "reddit" => format!("https://www.reddit.com/user/{name}"),
      "spotify" => format!("https://open.spotify.com/user/{id}"),
      "steam" => format!("https://steamcommunity.com/profiles/{id}"),
      "tiktok" => format!("https://www.tiktok.com/@{name}"),
      "twitch" => format!("https://www.twitch.tv/{name}"),
      "twitter" => format!("https://x.com/{name}"),
      "youtube" => format!("https://www.youtube.com/channel/{id}"),
      _ => String::new(),
   };
   let verified = if account.get("verified").and_then(|flag| flag.boolean()) == Some(true) { " ✓" } else { "" };
   Some(format!("{kind}: {name}{verified} {link}").trim_end().to_owned())
}

async fn show(user: u64) -> Result<(), String> {
   let profile = api::read(format!("/users/{user}/profile?with_mutual_guilds=false")).await?;
   let accounts: Vec<String> = kit::items(&profile, "connected_accounts").iter().filter_map(line).collect();
   let root = kit::lines(&accounts, "They show no connections")?;
   let mounted = TAB
      .with_borrow(|tab| tab.as_ref().map(|tab| tab.show(user, &root)))
      .ok_or("the tab is closed")?
      .map_err(|err| err.name().to_owned())?;
   SHOWN.set(Some(mounted));
   Ok(())
}

struct ShowConnections;

#[sunbird_sdk::plugin(
   grants: [discord_read],
   description: "Lists someone's connected accounts with their links. On Desktop it is in the menu on their messages",
   version: "0.1.0",
   author: "TheKodeToad",
)]
impl Plugin for ShowConnections {
   async fn init() -> Result<(), String> {
      TAB.set(Some(add_profile_tab(0, "Connections", 0)?));
      Ok(())
   }

   async fn ui_event(_tag: u32, event: Event, _place: Place) {
      if let Event::Opened(user) = event
         && let Err(err) = show(user).await
      {
         toast(&format!("Could not list connections: {err}"));
      }
   }
}
