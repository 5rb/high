//! Port of IRememberYou by zoodogood: keeps a list, on this device, of everyone you talked with.
#[path = "../../shared/events.rs"]
mod events;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::BTreeMap};

use exports::sunbird::plugin::{commands_handler::Outcome, ui_handler::Event};
use sunbird::plugin::{
   commands::{Command, register},
   gateway::{Payload, Subscription},
   host::{current_user, now},
   storage,
   types::Place,
   ui::{Mounted, copy, toast},
};

const KEY: &str = "people";
const MOST: usize = 5000;
const SHOWN: usize = 200;

#[derive(Clone, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Person {
   name:     String,
   username: String,
   seen:     u64,
}

type People = BTreeMap<String, Person>;

#[derive(Clone, Copy, sunbird_sdk::Tag)]
enum Hook {
   Message,
   Open,
   Copy,
}

thread_local! {
   static HELD: RefCell<Option<(Command, Vec<Subscription>)>> = const { RefCell::new(None) };
   static PAGE: RefCell<Option<Mounted>> = const { RefCell::new(None) };
   static PEOPLE: RefCell<People> = const { RefCell::new(BTreeMap::new()) };
}

fn list() -> Vec<String> {
   PEOPLE.with_borrow(|people| {
      let mut people: Vec<_> = people.iter().collect();
      people.sort_by_key(|(_, person)| std::cmp::Reverse(person.seen));
      people.iter().map(|(id, person)| format!("{} (@{}) · {id}", person.name, person.username)).collect()
   })
}

fn open() -> Result<(), String> {
   let all = list();
   let root = kit::lines(&all[..all.len().min(SHOWN)], "Nobody yet. People you talk with from now on show up here")?;
   root.insert(&kit::button(Hook::Copy.into(), &format!("Copy all {}", all.len()))?, None);
   PAGE.set(Some(kit::page("I Remember You", &root)?));
   Ok(())
}

struct IRememberYou;

#[sunbird_sdk::plugin(
   grants: [gateway],
   description: "Keeps a list on this device of the people you talk with, in case you lose them. /remembered opens it",
   version: "0.1.0",
   author: "zoodogood, keircn",
   tags: Hook,
)]
impl Plugin for IRememberYou {
   async fn init() -> Result<(), String> {
      PEOPLE.set(storage::get(KEY).and_then(|text| People::parse(&text)).unwrap_or_default());
      let command = register(Hook::Open.into(), "remembered", "Lists the people you talked with", None)
         .map_err(|err| format!("{err:?}"))?;
      HELD.set(Some((command, events::listen(&[(Hook::Message.into(), "MESSAGE_CREATE")]))));
      Ok(())
   }

   async fn gateway_event(_tag: Hook, payload: &Payload) {
      let Some(me) = current_user() else { return };
      let json = payload.json();
      let mentions = kit::items(&json, "mentions");
      let author = json.get("author");
      let mine = payload.author() == Some(me);
      // Who I answered or named, and who wrote to me directly or named me.
      let met = if mine {
         mentions
      } else if payload.guild().is_none() || mentions.iter().any(|user| kit::id(user, "id") == Some(me)) {
         author.into_iter().collect()
      } else {
         return;
      };
      let changed = PEOPLE.with_borrow_mut(|people| {
         let mut changed = false;
         for user in met {
            let Some(id) = kit::id(&user, "id").filter(|&id| id != me) else { continue };
            if user.get("bot").and_then(|bot| bot.boolean()) == Some(true) {
               continue;
            }
            let person = Person {
               name:     kit::name(&user),
               username: kit::string(&user, "username").unwrap_or_default(),
               seen:     now(),
            };
            let old = people.insert(id.to_string(), person.clone());
            // Saved at most hourly per person: the exact minute doesn't matter.
            changed |= old.is_none_or(|old| old.name != person.name || person.seen - old.seen.min(person.seen) > 3_600_000);
         }
         while people.len() > MOST {
            let oldest = people.iter().min_by_key(|(_, person)| person.seen).map(|(id, _)| id.clone());
            oldest.and_then(|id| people.remove(&id));
         }
         changed
      });
      if changed && let Err(err) = storage::set(KEY, &PEOPLE.with_borrow(|people| people.to_json())) {
         kit::warn(&format!("saving people: {err:?}"));
      }
   }

   async fn command(_tag: Hook, _args: String, _place: Place) -> Outcome {
      open().map_or_else(|err| Outcome::Reply(format!("Could not open the list: {err}")), |()| Outcome::None)
   }

   async fn ui_event(tag: Hook, event: Event, _place: Place) {
      if matches!((tag, event), (Hook::Copy, Event::Press)) {
         copy(&list().join("\n"));
         toast("Copied");
      }
   }
}
