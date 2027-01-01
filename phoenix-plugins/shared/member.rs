//! Edits to server members, for plugins with the `discord_write` grant.

use crate::sunbird::plugin::discord_write::{Write, WriteMethod, send};

/// Edits a server member, as Discord's own moderation menu does.
pub async fn edit_member(guild: u64, user: u64, body: &str) -> Result<(), u16> {
   let request = Write {
      method: WriteMethod::Patch,
      path:   format!("/guilds/{guild}/members/{user}"),
      body:   Some(body.to_owned()),
   };
   match send(request).await {
      Ok(reply) if (200..300).contains(&reply.status) => Ok(()),
      Ok(reply) => Err(reply.status),
      Err(_) => Err(0),
   }
}

/// What to tell the user when [`edit_member`] fails.
pub fn why(status: u16) -> &'static str {
   match status {
      403 => "you don't have permission",
      429 => "Discord is rate limiting you",
      0 => "Discord could not be reached",
      _ => "Discord refused it",
   }
}
