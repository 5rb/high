//! Port of ShowBadgesInChat. Draws the badges a message's author object tells of.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::HashMap};

use sunbird::plugin::{
   discord::{Interceptor, Request, Route, observe},
   entities::Body,
   gateway::{Payload, Subscription},
   json::Value,
   ui::{Decorator, Glyph, GlyphArt, Piece, Rendered, decorate},
};
use sunbird_sdk::{Api, Decoration};

const STAR: &str = "M12 2l3 7h7l-5.500 4.500L18.500 21 12 16.500 5.500 21l2-7.500L2 9h7z";
const SHIELD: &str = "M12 2l9 3v7c0 5-4 8.500-9 10-5-1.500-9-5-9-10V5z";
const HEXAGON: &str = "M12 2l9 5v10l-9 5-9-5V7z";
const BUG: &str = "M12 3a5 5 0 0 1 5 5h3v2h-3v2h4v2h-4a5 5 0 0 1-10 0H3v-2h4v-2H4V8h3a5 5 0 0 1 5-5z";
const CODE: &str = "M8 5l2 2-5 5 5 5-2 2-7-7zM16 5l7 7-7 7-2-2 5-5-5-5z";

/// Flag bit, name, shape and color of each badge.
const BADGES: [(u32, &str, &str, u32); 12] = [
   (0, "Discord Staff", SHIELD, 0xFF58_65F2),
   (1, "Partnered Server Owner", STAR, 0xFF58_65F2),
   (2, "HypeSquad Events", HEXAGON, 0xFFFB_B848),
   (3, "Bug Hunter", BUG, 0xFF3B_A55C),
   (6, "HypeSquad Bravery", HEXAGON, 0xFF9C_84EF),
   (7, "HypeSquad Brilliance", HEXAGON, 0xFFF4_7B67),
   (8, "HypeSquad Balance", HEXAGON, 0xFF45_DDC0),
   (9, "Early Supporter", STAR, 0xFF72_89DA),
   (14, "Golden Bug Hunter", BUG, 0xFFFF_D56C),
   (17, "Early Verified Bot Developer", CODE, 0xFF58_65F2),
   (18, "Moderator Programs Alumni", SHIELD, 0xFFFC_964B),
   (22, "Active Developer", CODE, 0xFF2E_A967),
];

type Held = (Decorator, Interceptor, Vec<Subscription>);

thread_local! {
   static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
   static FLAGS: RefCell<HashMap<u64, u64>> = RefCell::default();
}

fn learn(author: Option<&Value>) {
   let Some((user, flags)) = author.and_then(|author| Some((kit::id(author, "id")?, kit::id(author, "public_flags")?)))
   else {
      return;
   };
   if FLAGS.with_borrow_mut(|known| known.insert(user, flags)) != Some(flags) {
      HELD.with_borrow(|held| {
         if let Some((names, ..)) = held {
            names.invalidate(Some(user));
         }
      });
   }
}

struct ShowBadgesInChat;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_read],
   description: "Shows account badges like Active Developer and HypeSquad beside names in chat",
   version: "0.1.0",
   author: "Inbestigator, KrystalSkull",
)]
impl Plugin for ShowBadgesInChat {
   async fn init() -> Result<(), String> {
      let names = decorate(0, Decoration::AuthorName.name(), 0)?;
      let history = observe(0, &Route { method: None, endpoint: Api::Messages.into() });
      HELD.set(Some((names, history, events::listen(&[(0, "MESSAGE_CREATE")]))));
      Ok(())
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      learn(payload.json().get("author").as_ref());
   }

   async fn discord_response(_tag: u32, _request: Request, _status: u16, body: &Body) {
      for message in body.messages() {
         learn(message.json().get("author").as_ref());
      }
   }

   fn render(_tag: u32, user: u64) -> Option<Rendered> {
      let flags = FLAGS.with_borrow(|known| known.get(&user).copied())?;
      let pieces: Vec<Piece> = BADGES
         .iter()
         .filter(|(bit, ..)| flags >> bit & 1 == 1)
         .map(|&(_, name, shape, color)| Piece {
            text:  format!(" [{name}]"),
            color: Some(color),
            icons: vec![Glyph {
               art:   GlyphArt::Svg(format!(
                  r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{shape}"/></svg>"#
               )),
               color: Some(color),
               uri:   None,
            }],
         })
         .collect();
      (!pieces.is_empty()).then_some(Rendered { pieces, tint: None })
   }
}
