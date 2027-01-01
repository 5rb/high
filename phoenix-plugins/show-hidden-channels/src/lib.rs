//! Port of ShowHiddenChannels by BigDuck, AverageReactEnjoyer, D3SOX, Ven,
//! Nuckyz, Nickyux and dzshn. The channel list itself cannot be changed here,
//! so the hidden channels are on a page from the server's menu.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::HashSet};

use sunbird::plugin::{
   json::Value,
   ui::{Action, MenuTarget, Mounted, Node, TextStyle, add_menu_action, toast},
};

const ADMINISTRATOR: u64 = 1 << 3;
const VIEW: u64 = 1 << 10;

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
   static PAGE: RefCell<Option<Mounted>> = const { RefCell::new(None) };
}

struct Me {
   id:    u64,
   roles: HashSet<u64>,
   /// What the roles add up to before channels change it.
   base:  u64,
}

impl Me {
   fn sees(&self, server: u64, channel: &Value) -> bool {
      if self.base & ADMINISTRATOR != 0 {
         return true;
      }
      // @everyone's rule, then the roles' together, then your own.
      let mut held = self.base;
      let rules = kit::items(channel, "permission_overwrites");
      for step in 0..3 {
         let (mut allow, mut deny) = (0, 0);
         for rule in &rules {
            let id = kit::id(rule, "id").unwrap_or(0);
            let applies = match step {
               0 => id == server,
               1 => id != server && self.roles.contains(&id),
               _ => id == self.id,
            };
            if applies {
               allow |= kit::id(rule, "allow").unwrap_or(0);
               deny |= kit::id(rule, "deny").unwrap_or(0);
            }
         }
         held = held & !deny | allow;
      }
      held & VIEW != 0
   }
}

/// What a line starts with, by Discord's channel types. None for a category.
fn mark(kind: u64) -> Option<&'static str> {
   Some(match kind {
      2 => "🔊 ",
      4 => return None,
      5 => "📢 ",
      13 => "🎙 ",
      15 | 16 => "💬 ",
      _ => "# ",
   })
}

async fn hidden(server: u64) -> Result<(String, Vec<(String, TextStyle)>), String> {
   let guild = api::read(format!("/guilds/{server}")).await?;
   let member = api::read(format!("/users/@me/guilds/{server}/member")).await?;
   let channels = api::read(format!("/guilds/{server}/channels")).await?.items();
   let id = member.get("user").and_then(|user| kit::id(&user, "id")).ok_or("Discord did not say who you are")?;
   let held: HashSet<u64> = kit::items(&member, "roles").iter().filter_map(|role| role.unsigned()).collect();
   let roles = kit::items(&guild, "roles");
   let owner = kit::id(&guild, "owner_id") == Some(id);
   let base = roles
      .iter()
      .filter(|role| kit::id(role, "id").is_some_and(|role| role == server || held.contains(&role)))
      .filter_map(|role| kit::id(role, "permissions"))
      .fold(if owner { ADMINISTRATOR } else { 0 }, |all, more| all | more);
   let me = Me { id, roles: held, base };

   let role_name = |id: u64| roles.iter().find(|role| kit::id(role, "id") == Some(id)).and_then(|role| kit::string(role, "name"));
   let place = |channel: &Value| kit::id(channel, "position").unwrap_or(0);
   let parent = |channel: &Value| kit::id(channel, "parent_id");
   let mut shown: Vec<&Value> =
      channels.iter().filter(|channel| mark(kit::id(channel, "type").unwrap_or(0)).is_some() && !me.sees(server, channel)).collect();
   let category = |id: Option<u64>| id.and_then(|id| channels.iter().find(|channel| kit::id(channel, "id") == Some(id)));
   shown.sort_by_key(|channel| (category(parent(channel)).map(place), parent(channel), place(channel)));

   let mut lines = Vec::new();
   let mut last = None;
   for channel in shown {
      if last != Some(parent(channel)) {
         last = Some(parent(channel));
         let name = category(parent(channel)).and_then(|category| kit::string(category, "name"));
         lines.push((name.unwrap_or_else(|| "No category".to_owned()), TextStyle::Label));
      }
      let name = kit::string(channel, "name").unwrap_or_default();
      lines.push((format!("{}{name}", mark(kit::id(channel, "type").unwrap_or(0)).unwrap_or("")), TextStyle::Body));
      if let Some(topic) = kit::string(channel, "topic") {
         lines.push((topic, TextStyle::Muted));
      }
      let open: Vec<String> = kit::items(channel, "permission_overwrites")
         .iter()
         .filter(|rule| kit::id(rule, "allow").is_some_and(|allow| allow & VIEW != 0))
         .filter_map(|rule| role_name(kit::id(rule, "id")?))
         .collect();
      if !open.is_empty() {
         lines.push((format!("Open to: {}", open.join(", ")), TextStyle::Muted));
      }
   }
   Ok((kit::string(&guild, "name").unwrap_or_default(), lines))
}

fn show(name: &str, lines: &[(String, TextStyle)]) -> Result<Mounted, String> {
   let root: Node = kit::column()?;
   for (line, style) in lines {
      root.insert(&kit::text(line, *style)?, None);
   }
   if lines.is_empty() {
      root.insert(&kit::text("You can see every channel here", TextStyle::Muted)?, None);
   }
   kit::page(&format!("Hidden channels in {name}"), &root)
}

struct ShowHiddenChannels;

#[sunbird_sdk::plugin(
   grants: [discord_read],
   platform: "desktop",
   description: "Lists the channels a server hides from you, from the server's menu. Their messages stay out of reach",
   version: "0.1.0",
   author: "BigDuck, AverageReactEnjoyer, D3SOX, Ven, Nuckyz, Nickyux, dzshn",
)]
impl Plugin for ShowHiddenChannels {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_menu_action(0, MenuTarget::Guild, &kit::row("Hidden Channels", "Lock"))?));
      Ok(())
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, _id: u64) -> bool {
      true
   }

   async fn menu_action(_tag: u32, _child: Option<u32>, _target: MenuTarget, server: u64) {
      let opened = match hidden(server).await {
         Ok((name, lines)) => show(&name, &lines),
         Err(err) => Err(err),
      };
      match opened {
         Ok(page) => PAGE.set(Some(page)),
         Err(err) => toast(&format!("Could not list them: {err}")),
      }
   }
}
