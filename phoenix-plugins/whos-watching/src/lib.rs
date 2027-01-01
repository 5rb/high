//! Port of WhosWatching by fres. A button beside Mute while you stream, and a banner as people come
//! and go.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::BTreeSet};

use exports::sunbird::plugin::ui_handler::Event;
use sunbird::plugin::{
   gateway::{Payload, Subscription},
   host::current_user,
   types::{Icon, Place},
   ui::{Button, ButtonStyle, Component, Mounted, Node, mount, toast},
};
use sunbird_sdk::Slot;

const EYE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill-rule="evenodd" d="M12 5c5 0 9 3.500 11 7-2 3.500-6 7-11 7S3 15.500 1 12c2-3.500 6-7 11-7zm0 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8z"/></svg>"#;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "tell", title = "Tell me as people come and go", default = true)]
   tell: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   Change,
   End,
   Press,
}

#[derive(Default)]
struct State {
   hooks:    Vec<Subscription>,
   button:   Option<(Node, Mounted)>,
   page:     Option<Mounted>,
   watching: BTreeSet<u64>,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

fn button(count: usize) -> Component {
   Component::Button(Button {
      label:    format!("{count} watching"),
      icon:     Some(Icon::Svg(EYE.to_owned())),
      style:    ButtonStyle::Icon,
      active:   count > 0,
      disabled: false,
   })
}

fn show(count: usize) -> Result<(), String> {
   STATE.with_borrow_mut(|state| {
      if let Some((node, _)) = &state.button {
         return node.update(&button(count)).map_err(|err| err.name().to_owned());
      }
      let node = Node::create(Hook::Press.into(), &button(count)).map_err(|err| err.name().to_owned())?;
      let mounted = mount(Slot::AccountActions.name(), &node).map_err(|err| err.name().to_owned())?;
      state.button = Some((node, mounted));
      Ok(())
   })
}

/// Whether a stream key (`guild:<server>:<channel>:<user>` or `call:<channel>:<user>`) is mine.
fn mine(key: &str) -> bool {
   key.rsplit(':').next().and_then(|user| user.parse().ok()).is_some_and(|user| current_user() == Some(user))
}

async fn names(users: impl IntoIterator<Item = u64>) -> Vec<String> {
   let mut names = Vec::new();
   for user in users {
      names.push(events::user_name(user).await.unwrap_or_else(|| "Someone".to_owned()));
   }
   names
}

struct WhosWatching;

#[sunbird_sdk::plugin(
   grants: [gateway],
   platform: "desktop",
   settings: Options,
   description: "Shows who is watching your stream, from a button beside Mute, and tells you as people come and go",
   version: "0.1.0",
   author: "Fres, thororen",
   tags: Hook,
)]
impl Plugin for WhosWatching {
   async fn init() -> Result<(), String> {
      let hooks = events::listen(&[
         (Hook::Change.into(), "STREAM_CREATE"),
         (Hook::Change.into(), "STREAM_UPDATE"),
         (Hook::End.into(), "STREAM_DELETE"),
      ]);
      STATE.with_borrow_mut(|state| state.hooks = hooks);
      Ok(())
   }

   async fn gateway_event(tag: Hook, payload: &Payload) {
      let json = payload.json();
      if !kit::string(&json, "stream_key").is_some_and(|key| mine(&key)) {
         return;
      }
      if tag == Hook::End {
         STATE.with_borrow_mut(|state| {
            state.button = None;
            state.watching.clear();
         });
         return;
      }
      let new: BTreeSet<u64> = kit::items(&json, "viewer_ids").iter().filter_map(|id| id.unsigned()).collect();
      let old = STATE.with_borrow_mut(|state| std::mem::replace(&mut state.watching, new.clone()));
      if let Err(err) = show(new.len()) {
         kit::warn(&format!("the button: {err}"));
      }
      if Options::load().tell {
         for name in names(new.difference(&old).copied()).await {
            toast(&format!("{name} is watching"));
         }
         for name in names(old.difference(&new).copied()).await {
            toast(&format!("{name} stopped watching"));
         }
      }
   }

   async fn ui_event(tag: Hook, event: Event, _place: Place) {
      if tag != Hook::Press || !matches!(event, Event::Press) {
         return;
      }
      let users = STATE.with_borrow(|state| state.watching.clone());
      let page = kit::lines(&names(users).await, "Nobody is watching").and_then(|root| kit::page("Who's Watching", &root));
      match page {
         Ok(page) => STATE.with_borrow_mut(|state| state.page = Some(page)),
         Err(err) => toast(&format!("Could not open the list: {err}")),
      }
   }
}
