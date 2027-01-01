//! Port of ForceOwnerCrown by D3SOX and Nickyux.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::{Cell, RefCell}, collections::HashMap};

use sunbird::plugin::{
   host::{defer, sleep},
   stores::{Cell as Stored, sql},
   ui::{Decorator, Glyph, GlyphArt, Piece, Rendered, current_place, decorate},
};
use sunbird_sdk::Decoration;

const CROWN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M5 18h14v2H5zM4 7l4.500 4L12 5l3.500 6L20 7l-1.500 9h-13z"/></svg>"#;
const GOLD: u32 = 0xFFF0_B232;

thread_local! {
   static NAMES: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   /// Each server's owner, None for one that could not be read.
   static OWNERS: RefCell<HashMap<u64, Option<u64>>> = RefCell::default();
   /// The owner of the server on screen.
   static OWNER: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The server `channel` is in, from the `<server>:<channel>` key Discord
/// caches it under. 0 is a DM, None a channel not cached yet.
async fn server_of(channel: u64) -> Option<u64> {
   let query = "SELECT k FROM channels WHERE k LIKE ? LIMIT 1";
   let rows = sql(query.to_owned(), vec![format!("%:{channel:020}")]).await.ok()?;
   match rows.rows.into_iter().next()?.into_iter().next()? {
      Stored::Text(key) => key.split_once(':')?.0.parse().ok(),
      _ => None,
   }
}

async fn owner_of(server: u64) -> Option<u64> {
   if let Some(known) = OWNERS.with_borrow(|owners| owners.get(&server).copied()) {
      return known;
   }
   let owner = api::read(format!("/guilds/{server}")).await.ok().and_then(|server| kit::id(&server, "owner_id"));
   OWNERS.with_borrow_mut(|owners| owners.insert(server, owner));
   owner
}

struct ForceOwnerCrown;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_read],
   platform: "desktop",
   description: "Shows a crown beside the server owner in the member list, in large servers too",
   version: "0.1.0",
   author: "D3SOX, Nickyux",
)]
impl Plugin for ForceOwnerCrown {
   async fn init() -> Result<(), String> {
      NAMES.set(Some(decorate(0, Decoration::MemberName.name(), 0)?));
      defer(0, 0);
      Ok(())
   }

   /// A name is drawn without telling where, so this follows the open server.
   async fn deferred(_tag: u32, _id: u64) {
      let mut shown = None;
      loop {
         let channel = current_place().channel;
         let server = match channel {
            Some(channel) if shown != Some(channel) => server_of(channel).await,
            _ => None,
         };
         if let Some(server) = server {
            shown = channel;
            let owner = if server == 0 { None } else { owner_of(server).await };
            let before = OWNER.replace(owner);
            NAMES.with_borrow(|names| {
               if let Some(names) = names {
                  [before, owner].into_iter().flatten().for_each(|user| names.invalidate(Some(user)));
               }
            });
         }
         sleep(500).await;
      }
   }

   fn render(_tag: u32, user: u64) -> Option<Rendered> {
      let crown = Glyph { art: GlyphArt::Svg(CROWN.to_owned()), color: Some(GOLD), uri: None };
      (OWNER.get() == Some(user)).then(|| Rendered {
         pieces: vec![Piece { text: " 👑".to_owned(), color: Some(GOLD), icons: vec![crown] }],
         tint:   None,
      })
   }
}
