//! Port of RevealAllSpoilers by whqwert. The original answers a Ctrl click on a spoiler, this
//! one is in the message menu.
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use sunbird::plugin::{
   entities::{AttachmentFlags, Message},
   rewrite::enqueue_update,
   ui::{Action, add_message_action, toast},
};

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

/// `text` without the bars of its spoilers, leaving code alone.
fn reveal(text: &str) -> String {
   text
      .split('`')
      .enumerate()
      .map(|(at, part)| if at % 2 == 0 { part.replace("||", "") } else { part.to_owned() })
      .collect::<Vec<_>>()
      .join("`")
}

fn hidden(message: &Message) -> bool {
   message.content().is_some_and(|text| reveal(&text) != text)
      || message.attachments().iter().any(|file| file.flags().contains(AttachmentFlags::IS_SPOILER))
}

fn show(message: &Message) -> Result<(), String> {
   let copy = message.detach().map_err(|err| format!("{err:?}"))?;
   if let Some(text) = copy.content() {
      copy.set_content(&reveal(&text)).map_err(|err| format!("{err:?}"))?;
   }
   for file in copy.attachments() {
      file.set_flags(file.flags() - AttachmentFlags::IS_SPOILER).map_err(|err| format!("{err:?}"))?;
      if let Some(name) = file.filename().and_then(|name| name.strip_prefix("SPOILER_").map(str::to_owned)) {
         file.set_filename(&name).map_err(|err| format!("{err:?}"))?;
      }
   }
   enqueue_update(&copy).map_err(|err| format!("{err:?}"))
}

struct RevealAllSpoilers;

#[sunbird_sdk::plugin(
   grants: [rewrite],
   description: "Reveals every spoiler in a message at once, from the message menu. Only you see it",
   version: "0.1.0",
   author: "whqwert",
)]
impl Plugin for RevealAllSpoilers {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Reveal All Spoilers", "Eye"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      hidden(message)
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      if let Err(err) = show(message) {
         toast(&format!("Could not reveal them: {err}"));
      }
   }
}
