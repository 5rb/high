//! Port of MessageClickActions by Ven.
#[path = "../../shared/api.rs"]
mod api;
#[path = "../../shared/api_write.rs"]
mod api_write;
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::HashMap};

use sunbird::plugin::{
   discord_write::WriteMethod,
   entities::Message,
   host::{current_user, defer},
   ui::{Gesture, Mounted, add_double_tap, add_message_click, keys_held, toast},
};

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "delete", title = "Delete on click", description = "While Backspace is held", default = true)]
   delete: bool,
   #[setting(key = "edit", title = "Edit your own on double click", default = true)]
   edit:   bool,
   #[setting(key = "reply", title = "Reply to others on double click", default = true)]
   reply:  bool,
}

thread_local! {
   static HELD: RefCell<Vec<Mounted>> = const { RefCell::new(Vec::new()) };
   /// The channel of each message about to be deleted.
   static DOOMED: RefCell<HashMap<u64, u64>> = RefCell::default();
}

struct MessageClickActions;

#[sunbird_sdk::plugin(
   grants: [discord_write],
   platform: "windows",
   settings: Options,
   description: "Hold Backspace and click a message to delete it, double click to edit your own or reply to others",
   version: "0.1.0",
   author: "Ven",
)]
impl Plugin for MessageClickActions {
   async fn init() -> Result<(), String> {
      HELD.set(vec![add_message_click(0)?, add_double_tap(0)?]);
      Ok(())
   }

   fn message_clicked(_tag: u32, message: &Message) -> bool {
      if !Options::load().delete || !keys_held().is_some_and(|keys| keys.backspace) {
         return false;
      }
      let (Some(id), Some(channel)) = (message.id(), message.channel()) else { return false };
      if DOOMED.with_borrow_mut(|doomed| doomed.insert(id, channel)).is_none() {
         defer(0, id);
      }
      true
   }

   async fn deferred(_tag: u32, id: u64) {
      let Some(channel) = DOOMED.with_borrow(|doomed| doomed.get(&id).copied()) else { return };
      let path = format!("/channels/{channel}/messages/{id}");
      let result = api_write::change(WriteMethod::Delete, path, None).await;
      DOOMED.with_borrow_mut(|doomed| doomed.remove(&id));
      if let Err(err) = result {
         toast(&format!("Could not delete it: {err}"));
      }
   }

   fn double_tapped(_tag: u32, message: &Message) -> Option<Gesture> {
      let options = Options::load();
      // Two clicks with Backspace held were meant to delete.
      if keys_held().is_some_and(|keys| keys.backspace) {
         return None;
      }
      if message.author()?.id() == current_user() {
         options.edit.then_some(Gesture::Edit)
      } else {
         options.reply.then_some(Gesture::Reply)
      }
   }
}
