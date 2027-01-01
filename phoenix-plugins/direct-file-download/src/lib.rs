//! Port of DirectFileDownload.
#[path = "../../shared/download.rs"]
mod download;
#[path = "../../shared/kit.rs"]
mod kit;
#[path = "../../shared/save.rs"]
mod save;

use std::cell::RefCell;

use sunbird::plugin::{entities::Message, ui::{Action, add_message_action}};

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

struct DirectFileDownload;

#[sunbird_sdk::plugin(
   grants: [http, files],
   platform: "desktop",
   description: "Saves an attachment straight to your computer instead of opening the browser, from the message menu",
   version: "0.1.0",
   author: "imnotplayinginreallife",
)]
impl Plugin for DirectFileDownload {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Download File", "Download"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      !message.attachments().is_empty()
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      if let Some(file) = download::pick(download::files(message), "Which file?").await {
         save::save(&file.url, file.name).await;
      }
   }
}
