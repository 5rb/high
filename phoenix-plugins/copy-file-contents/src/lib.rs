//! Port of CopyFileContents by Obsidian and Nuckyz.
#[path = "../../shared/download.rs"]
mod download;
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use download::File;
use sunbird::plugin::{entities::Message, ui::{Action, add_message_action, copy, toast}};

const TEXT: [&str; 34] = [
   "txt", "md", "log", "json", "jsonc", "yml", "yaml", "toml", "ini", "cfg", "conf", "csv", "xml", "html", "css",
   "scss", "js", "jsx", "ts", "tsx", "rs", "py", "java", "kt", "c", "h", "cpp", "hpp", "cs", "go", "lua", "sh",
   "sql", "diff",
];

thread_local! {
   static ROW: RefCell<Option<Action>> = const { RefCell::new(None) };
}

fn is_text(file: &File) -> bool {
   file.kind.starts_with("text/")
      || file.name.rsplit_once('.').is_some_and(|(_, end)| TEXT.contains(&end.to_ascii_lowercase().as_str()))
}

fn texts(message: &Message) -> Vec<File> {
   download::files(message).into_iter().filter(is_text).collect()
}

struct CopyFileContents;

#[sunbird_sdk::plugin(
   grants: [http],
   description: "Copies what a text attachment says, from the message menu",
   version: "0.1.0",
   author: "Obsidian, Nuckyz",
)]
impl Plugin for CopyFileContents {
   async fn init() -> Result<(), String> {
      ROW.set(Some(add_message_action(0, &kit::row("Copy File Contents", "Copy"))?));
      Ok(())
   }

   fn action_visible(_tag: u32, message: &Message) -> bool {
      !texts(message).is_empty()
   }

   async fn message_action(_tag: u32, _child: Option<u32>, message: &Message) {
      let Some(file) = download::pick(texts(message), "Which file?").await else { return };
      match download::fetch_bytes(&file.url).await.map(String::from_utf8) {
         Ok(Ok(text)) => {
            copy(&text);
            toast("Copied");
         },
         Ok(Err(_)) => toast("That file isn't plain text"),
         Err(err) => toast(&format!("Could not copy: {err}")),
      }
   }
}
