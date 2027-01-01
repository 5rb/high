//! Port of ReplaceGoogleSearch by Moxxie and Ethan. Searches for a message's text: Phoenix has no
//! menu on selected text that a plugin can reach.
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use sunbird::plugin::{entities::Message, ui::{Action, add_message_action, open_url, toast}};

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum Engine {
   #[choice(value = "google", label = "Google")]
   Google,
   #[choice(value = "duckduckgo", label = "DuckDuckGo")]
   DuckDuckGo,
   #[choice(value = "brave", label = "Brave")]
   Brave,
   #[choice(value = "bing", label = "Bing")]
   Bing,
   #[choice(value = "yahoo", label = "Yahoo")]
   Yahoo,
   #[choice(value = "yandex", label = "Yandex")]
   Yandex,
   #[choice(value = "github", label = "GitHub")]
   GitHub,
   #[choice(value = "reddit", label = "Reddit")]
   Reddit,
   #[choice(value = "wikipedia", label = "Wikipedia")]
   Wikipedia,
}

impl Engine {
   const fn url(self) -> &'static str {
      match self {
         Self::Google => "https://www.google.com/search?q=",
         Self::DuckDuckGo => "https://duckduckgo.com/?q=",
         Self::Brave => "https://search.brave.com/search?q=",
         Self::Bing => "https://www.bing.com/search?q=",
         Self::Yahoo => "https://search.yahoo.com/search?p=",
         Self::Yandex => "https://yandex.com/search/?text=",
         Self::GitHub => "https://github.com/search?q=",
         Self::Reddit => "https://www.reddit.com/search?q=",
         Self::Wikipedia => "https://wikipedia.org/w/index.php?search=",
      }
   }
}

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "engine", title = "Search with", default = Engine::DuckDuckGo)]
   engine: Engine,
}

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

fn encode(text: &str) -> String {
   let mut url = String::new();
   for byte in text.bytes() {
      if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
         url.push(byte as char);
      } else {
         url.push_str(&format!("%{byte:02X}"));
      }
   }
   url
}

struct ReplaceGoogleSearch;

#[sunbird_sdk::plugin(
   // Opening a site outside Discord needs it.
   grants: [http],
   settings: Options,
   description: "Searches the web for a message's text with the engine you pick, from the message menu",
   version: "0.1.0",
   author: "Moxxie, Ethan",
)]
impl Plugin for ReplaceGoogleSearch {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Search The Web", "MagnifyingGlass"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      message.content().is_some_and(|text| !text.trim().is_empty())
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      let text: String = message.content().unwrap_or_default().trim().chars().take(300).collect();
      if let Err(err) = open_url(&format!("{}{}", Options::load().engine.url(), encode(&text))) {
         toast(&format!("Could not search: {}", err.name()));
      }
   }
}
