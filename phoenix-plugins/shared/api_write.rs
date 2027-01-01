//! Changes through Discord's API, for plugins with the `discord_write` grant.
#![allow(dead_code)]

use crate::{
   api::accept,
   sunbird::plugin::{
      discord_write::{Write, WriteMethod, send},
      json::Value,
   },
};

pub async fn change(method: WriteMethod, path: String, body: Option<serde_json::Value>) -> Result<Value, String> {
   let write = Write { method, path, body: body.map(|body| body.to_string()) };
   accept(&send(write).await.map_err(|err| format!("{err:?}"))?)
}
