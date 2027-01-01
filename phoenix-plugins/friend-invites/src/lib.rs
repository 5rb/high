//! Port of FriendInvites by afn and Dziurwa.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/api_write.rs"]
mod api_write;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use exports::sunbird::plugin::commands_handler::Outcome;
use serde_json::json;
use sunbird::plugin::{
   commands::{Command, register},
   discord_write::WriteMethod,
   json::Value,
   types::Place,
};

const PATH: &str = "/users/@me/invites";

#[derive(Clone, Copy, sunbird_sdk::Tag)]
enum Hook {
   Create,
   View,
   Revoke,
}

thread_local! {
   static COMMANDS: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
}

fn line(invite: &Value) -> Option<String> {
   let number = |key| invite.get(key).and_then(|value| value.unsigned()).unwrap_or(0);
   Some(format!("https://discord.gg/{} · used {} of {}", kit::string(invite, "code")?, number("uses"), number("max_uses")))
}

async fn run(tag: Hook) -> Result<String, String> {
   Ok(match tag {
      Hook::Create => {
         let invite = api_write::change(WriteMethod::Post, PATH.to_owned(), Some(json!({}))).await?;
         line(&invite).ok_or("Discord made no invite")?
      },
      Hook::View => {
         let lines: Vec<String> = api::read(PATH.to_owned()).await?.items().iter().filter_map(line).collect();
         if lines.is_empty() { "You have no friend invites".to_owned() } else { lines.join("\n") }
      },
      Hook::Revoke => {
         api_write::change(WriteMethod::Delete, PATH.to_owned(), None).await?;
         "Your friend invites no longer work".to_owned()
      },
   })
}

struct FriendInvites;

#[sunbird_sdk::plugin(
   grants: [discord_write],
   description: "Makes, lists and revokes friend invite links with /create-friend-invite, /view-friend-invites and /revoke-friend-invites",
   version: "0.1.0",
   author: "afn, Dziurwa",
   tags: Hook,
)]
impl Plugin for FriendInvites {
   async fn init() -> Result<(), String> {
      let commands = [
         (Hook::Create, "create-friend-invite", "Makes a friend invite link"),
         (Hook::View, "view-friend-invites", "Lists your friend invite links"),
         (Hook::Revoke, "revoke-friend-invites", "Revokes all your friend invite links"),
      ]
      .into_iter()
      .map(|(tag, name, about)| register(tag.into(), name, about, None).map_err(|err| format!("/{name}: {err:?}")))
      .collect::<Result<Vec<_>, _>>()?;
      COMMANDS.set(commands);
      Ok(())
   }

   async fn command(tag: Hook, _args: String, _place: Place) -> Outcome {
      Outcome::Reply(run(tag).await.unwrap_or_else(|err| format!("That didn't work: {err}")))
   }
}
