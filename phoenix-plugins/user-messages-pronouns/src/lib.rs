//! Port of UserMessagesPronouns by Tyman, TheKodeToad, Ven and Elvyra. Drawn under the message:
//! Desktop has no place for text beside the time.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{
   cell::{Cell, RefCell},
   collections::{HashMap, VecDeque},
};

use sunbird::plugin::{
   discord::get,
   host::{current_user, defer, sleep},
   stores::drawn_message,
   ui::{Decorator, Piece, Rendered, decorate},
};
use sunbird_sdk::Decoration;

/// Between profile requests, which Discord limits tightly.
const PAUSE: u32 = 1500;
const WAITING: usize = 50;
const GRAY: u32 = 0xFF94_9BA4;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "self", title = "Show on your own messages", default = true)]
   own: bool,
}

thread_local! {
   static LINES: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   /// None for someone who set no pronouns.
   static KNOWN: RefCell<HashMap<u64, Option<String>>> = RefCell::default();
   static QUEUE: RefCell<VecDeque<u64>> = const { RefCell::new(VecDeque::new()) };
   static WORKING: Cell<bool> = const { Cell::new(false) };
}

fn redraw() {
   LINES.with_borrow(|lines| {
      if let Some(lines) = lines {
         lines.invalidate(None);
      }
   });
}

struct UserMessagesPronouns;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_read],
   settings: Options,
   description: "Shows people's pronouns under their messages. Looks up one profile at a time, so they take a moment to appear",
   version: "0.1.0",
   author: "Tyman, TheKodeToad, Ven, Elvyra",
)]
impl Plugin for UserMessagesPronouns {
   async fn init() -> Result<(), String> {
      LINES.set(Some(decorate(0, Decoration::MessageHeader.name(), 0)?));
      Ok(())
   }

   fn render(_tag: u32, id: u64) -> Option<Rendered> {
      let author = drawn_message(id)?.author()?;
      let user = author.id()?;
      if author.bot() || current_user() == Some(user) && !Options::load().own {
         return None;
      }
      if let Some(known) = KNOWN.with_borrow(|known| known.get(&user).cloned()) {
         let piece = Piece { text: known?, color: Some(GRAY), icons: Vec::new() };
         return Some(Rendered { pieces: vec![piece], tint: None });
      }
      QUEUE.with_borrow_mut(|queue| {
         if queue.len() < WAITING && !queue.contains(&user) {
            queue.push_back(user);
         }
      });
      if !WORKING.replace(true) {
         defer(0, 0);
      }
      None
   }

   async fn deferred(_tag: u32, _id: u64) {
      while let Some(user) = QUEUE.with_borrow(|queue| queue.front().copied()) {
         let answer = get(format!("/users/{user}/profile?with_mutual_guilds=false")).await;
         if let Ok(answer) = &answer
            && answer.status == 429
         {
            sleep(60_000).await;
            continue;
         }
         // Someone whose profile can't be read counts as having none.
         let pronouns = answer
            .ok()
            .and_then(|answer| api::accept(&answer).ok())
            .and_then(|profile| kit::string(&profile.get("user_profile")?, "pronouns"));
         QUEUE.with_borrow_mut(VecDeque::pop_front);
         let shown = pronouns.is_some();
         KNOWN.with_borrow_mut(|known| known.insert(user, pronouns));
         if shown {
            redraw();
         }
         sleep(PAUSE).await;
      }
      WORKING.set(false);
   }

   async fn setting_changed(_key: OptionsKey, _options: Options) {
      redraw();
   }
}
