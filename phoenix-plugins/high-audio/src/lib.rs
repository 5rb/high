//! Leaves out the filters Discord puts on your microphone. The volume is never
//! touched, and the sound only by the tone, which starts off. `native/` does it
//! in Discord's engine, and this is the page.

use std::cell::Cell;

use sunbird::plugin::{
   log::{Level, write},
   native,
   settings::{self, SwitchSpec, Field, FieldKind, Kind, Value, define_page},
   ui::toast,
};

/// `dist/high-audio.dll`, which high-setup puts beside the plugin. The host only
/// goes to the address when that file is missing, and nothing answers there.
const LIBRARY: &str = include_str!("../native.sha256");
const ADDRESS: &str = "https://high.invalid/high-audio.dll";

thread_local! {
   static LOADED: Cell<Option<u32>> = const { Cell::new(None) };
}

/// In the order the library takes them.
const FILTERS: [(&str, &str, &str); 3] = [
   ("noise", "Turn off noise removal", "Music and quiet sounds pass whole. If you picked Krisp in Discord, turn that off there"),
   ("echo", "Turn off echo removal", "Keep this off if you listen on speakers, or others hear themselves"),
   ("cut", "Turn off the bass cut", "Discord has no setting of its own for this one"),
];

const TONE: &str = "tone";

fn page() -> Vec<Field> {
   let switch = |key: &str, title: &str, description: String, default| Field {
      key:         key.to_owned(),
      title:       title.to_owned(),
      description: Some(description),
      kind:        FieldKind::Basic(Kind::Switch(SwitchSpec { default, holds: None })),
   };
   let filters = FILTERS.iter().map(|&(key, title, description)| {
      switch(key, title, format!("{description}. Rejoin the call after changing it"), true)
   });
   let tone = "Changes how your voice sounds: a bit warmer and clearer, at the same volume. Works at once, no need to rejoin";
   filters.chain([switch(TONE, "Warmth and clarity", tone.to_owned(), false)]).collect()
}

/// Whether the tone can be had, once Discord's engine is running.
fn apply() -> bool {
   let Some(library) = LOADED.get() else { return false };
   let digits: Vec<u8> =
      FILTERS.iter().map(|(key, ..)| *key).chain([TONE]).map(|key| if matches!(settings::get(key), Value::Switch(true)) { b'1' } else { b'0' }).collect();
   match native::call(library, "filters", &digits) {
      Ok(works) => works.is_some_and(|works| works.get(1) == Some(&b'1')),
      Err(err) => {
         write(Level::Warn, &err);
         false
      },
   }
}

struct HighAudio;

#[sunbird_sdk::plugin(
   grants: [native],
   platform: ["windows-x86_64"],
   description: "Turns off the filters Discord puts on your microphone. Your volume stays as it is, and a warmer, clearer tone is there if you switch it on",
   version: "0.3.0",
   min_sunbird: "2026.12.19.2012",
   author: "high",
   warning: "Runs its own native code inside Discord to reach its sound engine",
)]
impl Plugin for HighAudio {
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

   async fn setting_changed(key: String, value: Value) {
      let tone = apply();
      if key == TONE && matches!(value, Value::Switch(true)) && !tone {
         toast("Warmth and clarity is not running: allow native code for high-audio, or this Discord build changed");
      }
   }
}
