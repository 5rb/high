//! Discord's API, for plugins with the `discord_read` or `discord_write` grant.
#![allow(dead_code)]

use crate::sunbird::plugin::{
   discord::{Response, get},
   json::Value,
};

pub fn why(status: u16) -> String {
   match status {
      401 | 403 => "you don't have permission".to_owned(),
      404 => "it's gone".to_owned(),
      429 => "too many requests, try again later".to_owned(),
      status => format!("Discord answered {status}"),
   }
}

/// The body of an answer that worked.
pub fn accept(response: &Response) -> Result<Value, String> {
   if !(200..300).contains(&response.status) {
      return Err(why(response.status));
   }
   let body = if response.body.is_empty() { "null" } else { &response.body };
   Value::parse(body).ok_or_else(|| "Discord's answer made no sense".to_owned())
}

pub async fn read(path: String) -> Result<Value, String> {
   accept(&get(path).await.map_err(|err| format!("{err:?}"))?)
}
