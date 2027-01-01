//! Port of FakeDeafen by desu and viciouscal.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/fakeDeafen

use std::cell::{
   Cell,
   RefCell,
};

use exports::sunbird::plugin::{
   gateway_send_handler::Verdict,
   ui_handler::Event,
};
use serde_json::Value;
use sunbird::plugin::{
   discord_write::{
      VoiceAction,
      voice,
   },
   gateway::{
      Filter,
      Payload,
      Subscription,
      subscribe,
   },
   gateway_send::{
      SendHook,
      intercept,
   },
   host::{
      current_user,
      sleep,
   },
   settings::{
      Keys,
      Shortcut,
      define_shortcuts,
   },
   types::{
      Icon,
      Place,
   },
   ui::{
      Button,
      ButtonStyle,
      Component,
      Mounted,
      Node,
      mount,
      toast,
   },
};
use sunbird_sdk::{
   Event as GatewayEvent,
   SendOp,
   Slot,
};

const ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 1c-4.97 0-9 4.03-9 9v7c0 1.66 1.34 3 3 3h3v-8H5v-2c0-3.87 3.13-7 7-7s7 3.13 7 7v2h-4v8h3c1.66 0 3-1.34 3-3v-7c0-4.97-4.03-9-9-9z"/></svg>"#;

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "mute", title = "Look muted", description = "To others, while it is on", default = true)]
   mute:   bool,
   #[setting(key = "deafen", title = "Look deafened", description = "To others, while it is on", default = true)]
   deafen: bool,
}

struct Held {
   node:     Node,
   _mounted: Mounted,
   _hook:    SendHook,
   _states:  Subscription,
}

/// Mute and deafen, as others see them.
type Seen = (bool, bool);

/// How long Discord gets to confirm, in steps of `STEP_MS`.
const STEPS: u32 = 15;
const STEP_MS: u32 = 200;
/// Between two presses. Discord holds back voice changes that come faster,
/// which leaves others looking at an old one.
const REST_MS: u32 = 1500;

thread_local! {
   static ON: Cell<bool> = const { Cell::new(false) };
   static BUSY: Cell<bool> = const { Cell::new(false) };
   /// The last state that went out for a call, and the last Discord confirmed.
   static SENT: Cell<Option<Seen>> = const { Cell::new(None) };
   static CONFIRMED: Cell<Option<Seen>> = const { Cell::new(None) };
   static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

fn button(on: bool, busy: bool) -> Component {
   Component::Button(Button {
      label:    if on { "Stop Fake Deafen" } else { "Fake Deafen" }.to_owned(),
      icon:     Some(Icon::Svg(ICON.to_owned())),
      style:    if on { ButtonStyle::Danger } else { ButtonStyle::Icon },
      active:   on,
      disabled: busy,
   })
}

/// The voice state `d` with the flags others should see, None when it is not
/// one or leaves the call.
fn disguised(d: &str, mute: bool, deafen: bool) -> Option<String> {
   let mut state = serde_json::from_str::<Value>(d).ok()?;
   let fields = state.as_object_mut()?;
   if fields.get("channel_id").is_none_or(Value::is_null) {
      return None;
   }
   if mute {
      fields.insert("self_mute".to_owned(), Value::Bool(true));
   }
   if deafen {
      fields.insert("self_deaf".to_owned(), Value::Bool(true));
   }
   Some(state.to_string())
}

fn redraw() {
   HELD.with_borrow(|held| {
      if let Some(held) = held {
         let _ = held.node.update(&button(ON.get(), BUSY.get()));
      }
   });
}

fn seen(d: &str) -> Option<Seen> {
   let state = serde_json::from_str::<Value>(d).ok()?;
   let flag = |key: &str| state.get(key).and_then(Value::as_bool) == Some(true);
   state.get("channel_id").is_some_and(|id| !id.is_null()).then(|| (flag("self_mute"), flag("self_deaf")))
}

/// Toggles deafen there and back, so Discord sends the voice state again.
async fn resend() -> Result<(), String> {
   for _ in 0..2 {
      voice(VoiceAction::ToggleDeafen).await.map_err(|err| err.to_string())?;
      sleep(250).await;
   }
   Ok(())
}

/// Sends the voice state again and says what others see now.
async fn apply() {
   SENT.set(None);
   if let Err(err) = resend().await {
      toast(&format!("Fake Deafen: {err}"));
      return;
   }
   let on = ON.get();
   if SENT.get().is_none() {
      toast(if on { "Fake Deafen is on for your next call" } else { "Fake Deafen is off" });
      return;
   }
   for _ in 0..STEPS {
      if CONFIRMED.get() == SENT.get() {
         toast(if on {
            "Fake Deafen is on: others see it, and you still hear them"
         } else {
            "Fake Deafen is off"
         });
         return;
      }
      sleep(STEP_MS).await;
   }
   toast("Fake Deafen: Discord has not confirmed the change. Wait a few seconds and press it again");
}

/// One change at a time. A press during one is dropped.
async fn change(flip: bool) {
   if BUSY.replace(true) {
      return;
   }
   ON.set(ON.get() ^ flip);
   redraw();
   apply().await;
   sleep(REST_MS).await;
   BUSY.set(false);
   redraw();
}

struct FakeDeafen;

#[sunbird_sdk::plugin(
   grants: [gateway, gateway_send, discord_write],
   platform: "desktop",
   settings: Options,
   description: "Shows you as deafened to others while you still hear them, from a button beside Mute or F9",
   version: "0.2.0",
   author: "desu, viciouscal",
)]
impl Plugin for FakeDeafen {
   async fn init() -> Result<(), String> {
      let hook = intercept(0, SendOp::VoiceStateUpdate.op())?;
      let states = subscribe(0, GatewayEvent::VoiceStateUpdate.name(), Filter {
         channel: None,
         guild:   None,
         author:  None,
      })
      .map_err(|err| format!("voice states are not available: {err:?}"))?;
      let node = Node::create(0, &button(false, false))?;
      let mounted = mount(Slot::AccountActions.name(), &node)?;
      define_shortcuts(&[Shortcut {
         key:         "toggle".to_owned(),
         title:       "Toggle Fake Deafen".to_owned(),
         description: None,
         default:     Keys {
            key:   "f9".to_owned(),
            ctrl:  false,
            shift: false,
            alt:   false,
         },
      }]);
      HELD.set(Some(Held {
         node,
         _mounted: mounted,
         _hook: hook,
         _states: states,
      }));
      Ok(())
   }

   fn gateway_send(_tag: u32, _op: u32, d: String) -> Verdict {
      let changed = ON
         .get()
         .then(Options::load)
         .and_then(|options| disguised(&d, options.mute, options.deafen));
      SENT.set(seen(changed.as_deref().unwrap_or(&d)));
      changed.map_or(Verdict::Keep, Verdict::Replace)
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      let state = payload.json();
      if state.get("user_id").and_then(|id| id.unsigned()) != current_user() {
         return;
      }
      let flag = |key: &str| state.get(key).and_then(|flag| flag.boolean()) == Some(true);
      CONFIRMED.set(Some((flag("self_mute"), flag("self_deaf"))));
   }

   async fn ui_event(_tag: u32, event: Event, _place: Place) {
      if matches!(event, Event::Press) {
         change(true).await;
      }
   }

   async fn setting_pressed(_key: String) {
      change(true).await;
   }

   async fn setting_changed(_key: OptionsKey, _options: Options) {
      if ON.get() {
         change(false).await;
      }
   }
}
