//! Port of ExpressionManager (EmoteCloner). Clones custom emojis; stickers need a file upload the
//! host has no call for.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/api_write.rs"]
mod api_write;
#[path = "../../shared/download.rs"]
mod download;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use serde_json::json;
use sunbird::plugin::{
   discord_write::WriteMethod,
   entities::Message,
   ui::{Action, add_message_action, choose, toast},
};

/// Administrator, Manage Expressions, Create Expressions.
const MANAGES: u64 = 1 << 3 | 1 << 30 | 1 << 43;
/// Discord's own limit for an emoji.
const LIMIT: usize = 256 << 10;

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

fn base64(bytes: &[u8]) -> String {
   const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
   let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
   for chunk in bytes.chunks(3) {
      let word = chunk.iter().enumerate().fold(0_u32, |word, (at, &byte)| word | u32::from(byte) << (16 - 8 * at));
      for at in 0..4 {
         text.push(if at <= chunk.len() { TABLE[(word >> (18 - 6 * at)) as usize & 63] as char } else { '=' });
      }
   }
   text
}

async fn pick(title: &str, names: &[String]) -> Option<usize> {
   if names.len() == 1 {
      return Some(0);
   }
   let rows = names.iter().map(|name| kit::choice(name, None)).collect();
   let at = usize::try_from(choose(Some(title.to_owned()), None, rows).await?).ok()?;
   (at < names.len()).then_some(at)
}

async fn clone(message: &Message) -> Result<Option<String>, String> {
   let emojis = kit::emojis(&message.content().unwrap_or_default());
   let names: Vec<String> = emojis.iter().map(|emoji| format!(":{}:", emoji.name)).collect();
   let Some(emoji) = pick("Which emoji?", &names).await.map(|at| &emojis[at]) else { return Ok(None) };

   let mut servers: Vec<(u64, String)> = api::read("/users/@me/guilds".to_owned())
      .await?
      .items()
      .iter()
      .filter(|server| {
         server.get("owner").and_then(|owner| owner.boolean()) == Some(true)
            || kit::id(server, "permissions").is_some_and(|held| held & MANAGES != 0)
      })
      .filter_map(|server| Some((kit::id(server, "id")?, kit::string(server, "name")?)))
      .collect();
   if servers.is_empty() {
      return Err("no server lets you add emojis".to_owned());
   }
   servers.sort_by_key(|(_, name)| name.to_lowercase());
   // Named even when there is one, so nothing is added to a server unseen.
   let rows = servers.iter().map(|(_, name)| kit::choice(name, None)).collect();
   let Some(at) = choose(Some(format!("Clone :{}: to", emoji.name)), None, rows).await else { return Ok(None) };
   let Some((server, server_name)) = usize::try_from(at).ok().and_then(|at| servers.get(at)) else {
      return Ok(None);
   };

   let kind = if emoji.animated { "gif" } else { "png" };
   let bytes = download::fetch_bytes(&format!("https://cdn.discordapp.com/emojis/{}.{kind}?size=128", emoji.id)).await?;
   if bytes.len() > LIMIT {
      return Err("the picture is over Discord's 256 KB limit".to_owned());
   }
   let body = json!({ "name": emoji.name, "image": format!("data:image/{kind};base64,{}", base64(&bytes)) });
   api_write::change(WriteMethod::Post, format!("/guilds/{server}/emojis"), Some(body)).await?;
   Ok(Some(format!("Added :{}: to {server_name}", emoji.name)))
}

struct ExpressionManager;

#[sunbird_sdk::plugin(
   grants: [discord_write, http],
   description: "Clones a custom emoji from a message to a server you manage, from the message menu",
   version: "0.1.0",
   author: "Ven, Nuckyz, scattagain, sadan",
)]
impl Plugin for ExpressionManager {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Clone Emoji", "Plus"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      !kit::emojis(&message.content().unwrap_or_default()).is_empty()
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      match clone(message).await {
         Ok(Some(done)) => toast(&done),
         Ok(None) => {},
         Err(err) => toast(&format!("Could not clone it: {err}")),
      }
   }
}
