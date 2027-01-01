//! Port of CustomUserColors by mochienya. Colors the message text: the host has no way to color
//! only the name.
#[path = "../../shared/kit.rs"]
mod kit;

use std::{cell::RefCell, collections::BTreeMap};

use sunbird::plugin::{
   storage,
   stores::drawn_message,
   ui::{Action, Choice, Decorator, MenuTarget, Rendered, add_menu_action, decorate, toast},
};
use sunbird_sdk::Decoration;

const KEY: &str = "colors";
const COLORS: [(&str, u32); 10] = [
   ("Red", 0xF2_3F43),
   ("Orange", 0xF5_8F3B),
   ("Yellow", 0xF0_B232),
   ("Green", 0x23_A55A),
   ("Teal", 0x1A_BC9C),
   ("Blue", 0x34_98DB),
   ("Blurple", 0x58_65F2),
   ("Purple", 0x9B_59B6),
   ("Pink", 0xEB_459E),
   ("White", 0xFF_FFFF),
];

type Colors = BTreeMap<String, u32>;

thread_local! {
   static HELD: RefCell<Option<(Decorator, Action)>> = const { RefCell::new(None) };
   static CHOSEN: RefCell<Colors> = const { RefCell::new(BTreeMap::new()) };
}

struct CustomUserColors;

#[sunbird_sdk::plugin(
   grants: [gateway],
   platform: "desktop",
   description: "Gives the messages of people you pick a color, from the menu on them. Only you see it",
   version: "0.1.0",
   author: "mochienya",
)]
impl Plugin for CustomUserColors {
   async fn init() -> Result<(), String> {
      CHOSEN.set(storage::get(KEY).and_then(|text| Colors::parse(&text)).unwrap_or_default());
      // After the other colors, so the one picked by hand wins.
      let text = decorate(0, Decoration::MessageText.name(), 200)?;
      HELD.set(Some((text, add_menu_action(0, MenuTarget::User, &kit::row("Message Color", "PaintPalette"))?)));
      Ok(())
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, _id: u64) -> bool {
      true
   }

   fn menu_children(_tag: u32, _target: MenuTarget, id: u64) -> Vec<Choice> {
      let mut rows: Vec<Choice> = COLORS.iter().map(|(name, _)| kit::choice(name, None)).collect();
      if CHOSEN.with_borrow(|chosen| chosen.contains_key(&id.to_string())) {
         rows.push(kit::choice("Remove", None));
      }
      rows
   }

   async fn menu_action(_tag: u32, child: Option<u32>, _target: MenuTarget, id: u64) {
      let Some(child) = child else { return };
      let saved = CHOSEN.with_borrow_mut(|chosen| {
         match COLORS.get(child as usize) {
            Some(&(_, color)) => chosen.insert(id.to_string(), color),
            None => chosen.remove(&id.to_string()),
         };
         storage::set(KEY, &chosen.to_json())
      });
      if let Err(err) = saved {
         toast(&format!("Could not save the color: {err:?}"));
      }
      HELD.with_borrow(|held| {
         if let Some((text, _)) = held {
            text.invalidate(None);
         }
      });
   }

   fn render(_tag: u32, id: u64) -> Option<Rendered> {
      let user = drawn_message(id)?.author()?.id()?;
      let color = CHOSEN.with_borrow(|chosen| chosen.get(&user.to_string()).copied())?;
      Some(Rendered { pieces: Vec::new(), tint: Some(0xFF00_0000 | color) })
   }
}
