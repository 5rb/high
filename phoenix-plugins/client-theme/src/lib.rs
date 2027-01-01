//! Port of ClientTheme by Nuckyz. Shades of one color over all of Discord.

use std::cell::RefCell;

use sunbird::plugin::{
   appearance::{Look, LookError, theme_css},
   log::{Level, write},
   settings::{self, Field, FieldKind, Value, define_page},
};

const KEY: &str = "color";
/// The original's default.
const DEFAULT: &str = "#313338";

thread_local! {
   static SHOWN: RefCell<Option<Look>> = const { RefCell::new(None) };
}

/// Hue in degrees, then saturation and lightness from 0 to 1.
fn hsl(rgb: u32) -> (f32, f32, f32) {
   let [r, g, b] = [rgb >> 16, rgb >> 8, rgb].map(|part| (part & 0xFF) as f32 / 255.0);
   let (max, min) = (r.max(g).max(b), r.min(g).min(b));
   let (light, spread) = (f32::midpoint(max, min), max - min);
   if spread == 0.0 {
      return (0.0, 0.0, light);
   }
   let hue = if max == r {
      ((g - b) / spread).rem_euclid(6.0)
   } else if max == g {
      (b - r) / spread + 2.0
   } else {
      (r - g) / spread + 4.0
   };
   (hue * 60.0, spread / (1.0 - (2.0 * light - 1.0).abs()), light)
}

fn hex((hue, saturation, light): (f32, f32, f32)) -> String {
   let strength = saturation * light.min(1.0 - light);
   let part = |n: f32| {
      let k = (n + hue / 30.0) % 12.0;
      ((light - strength * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
   };
   format!("#{:02x}{:02x}{:02x}", part(0.0), part(8.0), part(4.0))
}

fn css(rgb: u32) -> String {
   let (hue, saturation, light) = hsl(rgb);
   let bright = light > 0.5;
   let shade = |by: f32| hex((hue, saturation, (light + by).clamp(0.02, 0.98)));
   let text = |light: f32| hex((hue, saturation.min(0.2), light));
   let colors = [
      ("bg-tertiary", shade(-0.08)),
      ("bg-secondary", shade(-0.04)),
      ("bg-primary", shade(0.0)),
      ("bg-elevated", shade(if bright { -0.02 } else { 0.05 })),
      ("text-normal", text(if bright { 0.12 } else { 0.90 })),
      ("text-muted", text(if bright { 0.35 } else { 0.68 })),
      ("ui-border-color", shade(if bright { -0.14 } else { 0.10 })),
   ];
   let mut css = if bright { "/* @mode light */ :root {" } else { ":root {" }.to_owned();
   for (name, color) in colors {
      css.push_str(&format!(" --{name}: {color};"));
   }
   css + " }"
}

fn apply() {
   let color = match settings::get(KEY) {
      Value::Text(text) => u32::from_str_radix(text.trim_start_matches('#'), 16).ok(),
      _ => None,
   };
   // The old look goes first, so dropping it cannot take back the new one.
   SHOWN.set(None);
   let Some(color) = color else { return };
   match theme_css(&css(color & 0xFF_FFFF)) {
      Ok(look) => SHOWN.set(Some(look)),
      Err(LookError::Failed(why)) => write(Level::Warn, &why),
      Err(LookError::NotOnThisPlatform) => {},
   }
}

struct ClientTheme;

#[sunbird_sdk::plugin(
   grants: [],
   platform: "desktop",
   description: "Colors all of Discord with shades of one color you pick",
   version: "0.1.0",
   min_sunbird: "2026.12.19.2012",
   author: "Nuckyz",
)]
impl Plugin for ClientTheme {
   async fn init() -> Result<(), String> {
      define_page(&[Field {
         key:         KEY.to_owned(),
         title:       "Color".to_owned(),
         description: Some("A light color makes a light theme".to_owned()),
         kind:        FieldKind::Color(DEFAULT.to_owned()),
      }]);
      apply();
      Ok(())
   }

   async fn setting_changed(_key: String, _value: Value) {
      apply();
   }
}
