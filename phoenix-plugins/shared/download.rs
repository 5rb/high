//! Attachments, for plugins with the `http` grant.
#![allow(dead_code)]

use crate::sunbird::plugin::{
   entities::Message,
   http::{Method, Request, fetch},
   ui::{Choice, choose},
};

pub struct File {
   pub name: String,
   pub url:  String,
   pub kind: String,
}

pub fn files(message: &Message) -> Vec<File> {
   let mut found = Vec::new();
   for attachment in message.attachments() {
      if let Some(url) = attachment.url() {
         found.push(File {
            name: attachment.filename().unwrap_or_else(|| "file".to_owned()),
            url,
            kind: attachment.content_type().unwrap_or_default(),
         });
      }
   }
   found
}

/// The only file, or the one the user picks.
pub async fn pick(mut files: Vec<File>, title: &str) -> Option<File> {
   if files.len() > 1 {
      let rows: Vec<Choice> =
         files.iter().map(|file| Choice { label: file.name.clone(), icon: None, danger: false }).collect();
      let at = choose(Some(title.to_owned()), None, rows).await?;
      let at = usize::try_from(at).ok()?;
      return (at < files.len()).then(|| files.swap_remove(at));
   }
   files.pop()
}

pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
   // Only Discord's own hosts, whatever a message claims.
   if !["https://cdn.discordapp.com/", "https://media.discordapp.net/"].iter().any(|host| url.starts_with(host)) {
      return Err("the file isn't on Discord".to_owned());
   }
   let request = Request { method: Method::Get, url: url.to_owned(), headers: Vec::new(), body: None };
   let response = fetch(request).await.map_err(String::from)?;
   if response.status != 200 {
      return Err(format!("the server answered {}", response.status));
   }
   Ok(response.body)
}
