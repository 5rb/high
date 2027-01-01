//! Gateway subscriptions, for plugins with the `gateway` grant.
#![allow(dead_code)]

use crate::sunbird::plugin::{
   gateway::{Filter, Subscription, subscribe},
   log::{Level, write},
   stores::{Cell, sql},
};

pub const ALL: Filter = Filter { channel: None, guild: None, author: None };

/// Subscribes to every event this build has.
pub fn listen(events: &[(u32, &str)]) -> Vec<Subscription> {
   events
      .iter()
      .filter_map(|&(tag, event)| match subscribe(tag, event, ALL) {
         Ok(held) => Some(held),
         Err(err) => {
            write(Level::Warn, &format!("{event} is not tracked: {err:?}"));
            None
         },
      })
      .collect()
}

/// The cached name of `user`.
pub async fn user_name(user: u64) -> Option<String> {
   let query = "SELECT coalesce(json_extract(CAST(v AS TEXT), '$.global_name'), \
                json_extract(CAST(v AS TEXT), '$.username')) FROM users WHERE k = ? LIMIT 1";
   let rows = sql(query.to_owned(), vec![format!("{user:020}")]).await.ok()?;
   match rows.rows.into_iter().next()?.into_iter().next()? {
      Cell::Text(name) => Some(name),
      Cell::Blob(bytes) => String::from_utf8(bytes).ok(),
      _ => None,
   }
}
