//! Port of MessageLinkEmbeds by TheSun, Ven and RyanCaoDev. Shows new messages' links by itself in
//! the open channel, and any other from the message menu.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use serde_json::{Value as Json, json};
use sunbird::plugin::{
   entities::Message,
   gateway::{Payload, Subscription},
   json::Value,
   rewrite::enqueue_update,
   stores::find_message,
   ui::{Action, add_message_action, current_place, toast},
};

/// Linked messages shown under one message.
const MOST: usize = 3;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "auto",
      title = "Show by itself",
      description = "For new messages in the channel you have open",
      default = true
   )]
   auto: bool,
}

type Held = (Action, Vec<Subscription>);

thread_local! {
   static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

#[derive(Debug, PartialEq, Eq)]
struct Link {
   url:     String,
   channel: u64,
   message: u64,
}

fn links(text: &str) -> Vec<Link> {
   let mut found: Vec<Link> = Vec::new();
   for start in text.match_indices("https://").map(|(at, _)| at) {
      let url = text[start..].split(|char: char| char.is_whitespace() || "<>)|".contains(char)).next().unwrap_or("");
      let rest = ["discord.com", "ptb.discord.com", "canary.discord.com"]
         .iter()
         .find_map(|host| url.strip_prefix("https://")?.strip_prefix(host)?.strip_prefix("/channels/"));
      let Some(rest) = rest else { continue };
      let mut parts = rest.split('/').skip(1).map(|part| {
         let end = part.find(|char: char| !char.is_ascii_digit()).unwrap_or(part.len());
         part[..end].parse::<u64>().ok()
      });
      if let (Some(Some(channel)), Some(Some(message))) = (parts.next(), parts.next())
         && !found.iter().any(|link| link.message == message)
      {
         found.push(Link { url: url.to_owned(), channel, message });
      }
   }
   found.truncate(MOST);
   found
}

fn embed(link: &Link, linked: &Value) -> Option<Json> {
   let author = linked.get("author")?;
   let user = kit::id(&author, "id")?;
   let mut text = kit::string(linked, "content").unwrap_or_default();
   let files = kit::items(linked, "attachments");
   let picture = files
      .iter()
      .find(|file| kit::string(file, "content_type").is_some_and(|kind| kind.starts_with("image/")))
      .and_then(|file| kit::string(file, "url"));
   if text.is_empty() && picture.is_none() {
      text = "*No text to show*".to_owned();
   }
   let mut head = json!({ "name": kit::name(&author) });
   if let Some(hash) = kit::string(&author, "avatar") {
      head["icon_url"] = json!(format!("https://cdn.discordapp.com/avatars/{user}/{hash}.png"));
   }
   let mut embed = json!({
      "type": "rich",
      "author": head,
      "description": text,
      "url": link.url,
      "footer": { "text": "Linked message" },
   });
   if let Some(time) = kit::string(linked, "timestamp") {
      embed["timestamp"] = json!(time);
   }
   if let Some(url) = picture {
      embed["image"] = json!({ "url": url });
   }
   Some(embed)
}

async fn show(message: &Message) -> Result<(), String> {
   let mut added = Vec::new();
   for link in links(&message.content().unwrap_or_default()) {
      let path = format!("/channels/{}/messages?limit=1&around={}", link.channel, link.message);
      let linked = api::read(path).await?.items().into_iter().find(|found| kit::id(found, "id") == Some(link.message));
      added.extend(linked.and_then(|linked| embed(&link, &linked)));
   }
   if added.is_empty() {
      return Err("it's gone".to_owned());
   }
   let copy = message.detach().map_err(|err| format!("{err:?}"))?;
   let json = copy.json();
   let mut embeds: Vec<Json> =
      kit::items(&json, "embeds").iter().filter_map(|embed| serde_json::from_str(&embed.to_text()).ok()).collect();
   embeds.retain(|embed| !added.iter().any(|new| new["url"] == embed["url"]));
   embeds.extend(added);
   if !json.set("embeds", &Json::Array(embeds).to_string()) {
      return Err("the message can't be changed".to_owned());
   }
   enqueue_update(&copy).map_err(|err| format!("{err:?}"))
}

struct MessageLinkEmbeds;

#[sunbird_sdk::plugin(
   grants: [rewrite, discord_read],
   settings: Options,
   description: "Shows the message a Discord link points to under the message that links it",
   version: "0.1.0",
   author: "TheSun, Ven, RyanCaoDev",
)]
impl Plugin for MessageLinkEmbeds {
   async fn init() -> Result<(), String> {
      let row = add_message_action(0, &kit::row("Show Linked Message", "Link"))?;
      HELD.set(Some((row, events::listen(&[(0, "MESSAGE_CREATE")]))));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      !links(&message.content().unwrap_or_default()).is_empty()
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      if let Err(err) = show(message).await {
         toast(&format!("Could not show it: {err}"));
      }
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      if payload.channel().is_none()
         || payload.channel() != current_place().channel
         || links(&payload.content().unwrap_or_default()).is_empty()
         || !Options::load().auto
      {
         return;
      }
      let Some(id) = payload.id() else { return };
      let message = match find_message(id).await {
         Some(message) => Some(message),
         None => payload.message(),
      };
      if let Some(message) = message
         && let Err(err) = show(&message).await
      {
         kit::warn(&format!("linked message: {err}"));
      }
   }
}
