//! Port of IrcColors by Grzesiek11. Colors the message text: the host has no way to color only
//! the name.
#[path = "../../shared/kit.rs"]
mod kit;

use std::cell::RefCell;

use sunbird::plugin::{stores::drawn_message, ui::{Decorator, Rendered, decorate}};
use sunbird_sdk::Decoration;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "lightness", title = "Lightness", description = "In percent. Change it if the colors are too light or too dark", default = 70.0)]
   lightness: f64,
   #[setting(key = "strength", title = "Strength", description = "In percent, how much of the color mixes into the text", default = 80.0)]
   strength:  f64,
}

thread_local! {
   static TEXT: RefCell<Option<Decorator>> = const { RefCell::new(None) };
}

/// FNV-1a, so that ids next to each other differ.
fn hue(user: u64) -> f64 {
   let hash = user.to_le_bytes().iter().fold(0x811C_9DC5_u32, |hash, &byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
   f64::from(hash % 360)
}

/// `hue` in degrees and `lightness` from 0 to 1, fully saturated, as RGB.
fn rgb(hue: f64, lightness: f64) -> u32 {
   let reach = lightness.min(1.0 - lightness);
   [0.0, 8.0, 4.0].iter().fold(0, |color, offset| {
      let k = (offset + hue / 30.0) % 12.0;
      let part = lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
      #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a share of 255")]
      let part = (part * 255.0).round() as u32;
      color << 8 | part
   })
}

struct IrcColors;

#[sunbird_sdk::plugin(
   grants: [gateway],
   platform: "desktop",
   settings: Options,
   description: "Gives everyone's messages a color of their own, like IRC clients do",
   version: "0.1.0",
   author: "Grzesiek11, jamesbt365",
)]
impl Plugin for IrcColors {
   async fn init() -> Result<(), String> {
      TEXT.set(Some(decorate(0, Decoration::MessageText.name(), -200)?));
      Ok(())
   }

   fn render(_tag: u32, id: u64) -> Option<Rendered> {
      let user = drawn_message(id)?.author()?.id()?;
      let options = Options::load();
      #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a share of 255")]
      let alpha = (options.strength.clamp(0.0, 100.0) * 2.55) as u32;
      let color = rgb(hue(user), options.lightness.clamp(0.0, 100.0) / 100.0);
      Some(Rendered { pieces: Vec::new(), tint: Some(alpha << 24 | color) })
   }

   async fn setting_changed(_key: OptionsKey, _options: Options) {
      TEXT.with_borrow(|text| {
         if let Some(text) = text {
            text.invalidate(None);
         }
      });
   }
}
