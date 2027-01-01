//! Port of BetterMicrophone by philhk: a higher bitrate for your voice. The
//! original's stereo is left out, since Discord Phoenix sends one channel.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/betterMicrophone.desktop

use std::cell::Cell;

use sunbird::plugin::{
   log::{Level, write},
   native,
   settings::{self, Choice, Field, FieldKind, Kind, Select, Value, define_page},
};

/// `dist/better-microphone.dll`, which high-setup puts beside the plugin. The host only
/// goes to the address when that file is missing, and nothing answers there.
const LIBRARY: &str = include_str!("../native.sha256");
const ADDRESS: &str = "https://high.invalid/better-microphone.dll";

thread_local! {
   static LOADED: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Kilobits per second, the original's two profiles.
const QUALITIES: [(&str, &str); 2] = [("96", "Normal (96 kbps)"), ("320", "High (320 kbps)")];

fn page() -> Vec<Field> {
   vec![Field {
      key:         "quality".to_owned(),
      title:       "Voice quality".to_owned(),
      description: Some("Discord sends 64 kbps. Only the quality rises, never the volume. Rejoin the call after changing it".to_owned()),
      kind:        FieldKind::Basic(Kind::Select(Select {
         options: QUALITIES.iter().map(|&(value, label)| Choice { value: value.to_owned(), label: label.to_owned() }).collect(),
         default: QUALITIES[0].0.to_owned(),
      })),
   }]
}

fn apply() {
   let Some(library) = LOADED.get() else { return };
   let Value::Text(quality) = settings::get("quality") else { return };
   if let Err(err) = native::call(library, "quality", quality.as_bytes()) {
      write(Level::Warn, &err);
   }
}

struct BetterMicrophone;

#[sunbird_sdk::plugin(
   grants: [native],
   platform: ["windows-x86_64"],
   description: "Sends your voice at a higher bitrate than Discord does, without changing its volume",
   version: "0.1.0",
   min_sunbird: "2026.12.19.2012",
   author: "philhk, viciouscal",
   warning: "Runs its own native code inside Discord to reach its voice encoder",
)]
impl Plugin for BetterMicrophone {
   async fn init() -> Result<(), String> {
      define_page(&page());
      // The host asks to allow native code by itself, and starts this again after.
      match native::load(ADDRESS.to_owned(), LIBRARY.trim().to_owned()).await {
         Ok(library) => LOADED.set(Some(library)),
         Err(err) => write(Level::Warn, &format!("not running: {err}")),
      }
      apply();
      Ok(())
   }

   async fn setting_changed(_key: String, _value: Value) {
      apply();
   }
}
