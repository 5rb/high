//! What most ports share: menu rows, simple pages and log lines.
#![allow(dead_code)]

use crate::sunbird::plugin::{
   json::Value,
   log::{Level, write},
   types::Icon,
   ui::{
      Align, Button, ButtonStyle, Choice, Component, MessageAction, Mounted, Node, Space, Stack, Text, TextStyle,
      open_page,
   },
};

pub fn warn(text: &str) {
   write(Level::Warn, text);
}

pub fn choice(label: &str, icon: Option<&str>) -> Choice {
   Choice {
      label:  label.to_owned(),
      icon:   icon.map(|name| Icon::Mana(name.to_owned())),
      danger: false,
   }
}

/// A menu row shown only where the plugin's `*_visible` says so.
pub fn row(label: &str, icon: &str) -> MessageAction {
   MessageAction {
      row:         choice(label, Some(icon)),
      priority:    0,
      conditional: true,
      children:    Vec::new(),
   }
}

pub fn column() -> Result<Node, String> {
   let stack = Stack { gap: Space::Sm, align: Align::Stretch, wrap: false };
   Node::create(0, &Component::Column(stack)).map_err(|err| err.name().to_owned())
}

pub fn text(value: &str, style: TextStyle) -> Result<Node, String> {
   let text = Text { value: value.to_owned(), style, color: None };
   Node::create(0, &Component::Text(text)).map_err(|err| err.name().to_owned())
}

pub fn button(tag: u32, label: &str) -> Result<Node, String> {
   let button = Button {
      label:    label.to_owned(),
      icon:     None,
      style:    ButtonStyle::Secondary,
      active:   false,
      disabled: false,
   };
   Node::create(tag, &Component::Button(button)).map_err(|err| err.name().to_owned())
}

/// A column of lines, or `empty` when there are none.
pub fn lines(lines: &[String], empty: &str) -> Result<Node, String> {
   let root = column()?;
   for line in lines {
      root.insert(&text(line, TextStyle::Body)?, None);
   }
   if lines.is_empty() {
      root.insert(&text(empty, TextStyle::Muted)?, None);
   }
   Ok(root)
}

pub fn page(title: &str, root: &Node) -> Result<Mounted, String> {
   open_page(title, root).map_err(|err| err.name().to_owned())
}

pub fn string(json: &Value, key: &str) -> Option<String> {
   json.get(key)?.text().filter(|text| !text.is_empty())
}

pub fn id(json: &Value, key: &str) -> Option<u64> {
   json.get(key)?.unsigned()
}

pub fn items(json: &Value, key: &str) -> Vec<Value> {
   json.get(key).map(|list| list.items()).unwrap_or_default()
}

/// The name people see on a user object.
pub fn name(user: &Value) -> String {
   string(user, "global_name").or_else(|| string(user, "username")).unwrap_or_else(|| "Someone".to_owned())
}

/// A custom emoji as written in a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emoji {
   pub animated: bool,
   pub name:     String,
   pub id:       u64,
}

/// The custom emojis of `text`, each once, in order.
pub fn emojis(text: &str) -> Vec<Emoji> {
   let mut found: Vec<Emoji> = Vec::new();
   for part in text.split('<').skip(1) {
      let Some((inside, _)) = part.split_once('>') else { continue };
      let mut fields = inside.split(':');
      let animated = match fields.next() {
         Some("") => false,
         Some("a") => true,
         _ => continue,
      };
      let (Some(name), Some(Ok(id)), None) = (fields.next(), fields.next().map(str::parse), fields.next()) else {
         continue;
      };
      let emoji = Emoji { animated, name: name.to_owned(), id };
      if !name.is_empty() && !found.contains(&emoji) {
         found.push(emoji);
      }
   }
   found
}
