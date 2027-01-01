//! Port of DontControlMe.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/DontControlMe
//!
//! Plugins cannot join a voice channel, so unlike the original this cannot
//! reconnect after a disconnect.

#[path = "../../shared/member.rs"]
mod member;
#[path = "../../shared/voice.rs"]
mod voice;

use std::cell::RefCell;

use exports::sunbird::plugin::voice_join_handler::Verdict;
use sunbird::plugin::{
   gateway::{
      Payload,
      Subscription,
   },
   host::{
      current_user,
      now,
   },
   ui::{
      Action,
      Choice,
      MenuAction,
      MenuTarget,
      Mounted,
      add_menu_action,
      hook_voice_join_requests,
      toast,
   },
};

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "autoUnmute",
      title = "Undo a server mute",
      description = "Needs the Mute Members permission",
      default = true
   )]
   unmute:   bool,
   #[setting(
      key = "autoUndeafen",
      title = "Undo a server deafen",
      description = "Needs the Deafen Members permission",
      default = true
   )]
   undeafen: bool,
   #[setting(
      key = "moveToPinned",
      title = "Go back to the pinned channel when moved",
      description = "Needs the Move Members permission",
      default = true
   )]
   go_back:  bool,
}

/// Between two actions, so two moderators' clients cannot loop.
const COOLDOWN_MS: u64 = 1500;

#[derive(Default)]
struct State {
   calls:  voice::Calls,
   pinned: Option<u64>,
   last:   u64,
   held:   Option<(Action, Option<Mounted>, Vec<Subscription>)>,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

/// What undoes `call`, as a request body.
fn undo(call: voice::Call, pinned: Option<u64>, options: &Options) -> Option<String> {
   let mut fields = Vec::new();
   if options.unmute && call.mute {
      fields.push(r#""mute":false"#.to_owned());
   }
   if options.undeafen && call.deaf {
      fields.push(r#""deaf":false"#.to_owned());
   }
   if options.go_back
      && let Some(pinned) = pinned
      && pinned != call.channel
   {
      fields.push(format!(r#""channel_id":"{pinned}""#));
   }
   (!fields.is_empty()).then(|| format!("{{{}}}", fields.join(",")))
}

struct DontControlMe;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_write],
   platform: "desktop",
   settings: Options,
   description: "Undoes a server mute or deafen on you, and takes you back to a pinned channel when you are moved",
   version: "0.1.0",
   author: "viciouscal",
)]
impl Plugin for DontControlMe {
   async fn init() -> Result<(), String> {
      let hooks = voice::watch(0)?;
      let action = add_menu_action(0, MenuTarget::Channel, &MenuAction {
         row:         Choice {
            label:  "Pin Me Here (on/off)".to_owned(),
            icon:   None,
            danger: false,
         },
         priority:    0,
         conditional: true,
         children:    vec![],
      })?;
      // Without it a move of your own is taken back too.
      let joins = hook_voice_join_requests(0).ok();
      STATE.with_borrow_mut(|state| state.held = Some((action, joins, hooks)));
      Ok(())
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, id: u64) -> bool {
      STATE.with_borrow(|state| {
         state.pinned == Some(id)
            || current_user()
               .and_then(|me| state.calls.get(me))
               .is_some_and(|call| call.guild.is_some() && call.channel == id)
      })
   }

   async fn menu_action(_tag: u32, _child: Option<u32>, _target: MenuTarget, id: u64) {
      let pinned = STATE.with_borrow_mut(|state| {
         state.pinned = (state.pinned != Some(id)).then_some(id);
         state.pinned.is_some()
      });
      toast(if pinned { "Pinned to this channel" } else { "Unpinned" });
   }

   /// Choosing another channel yourself ends the pin.
   fn voice_join_requested(_tag: u32, channel: u64) -> Verdict {
      STATE.with_borrow_mut(|state| {
         if state.pinned.is_some_and(|pinned| pinned != channel) {
            state.pinned = None;
         }
      });
      Verdict::Keep
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      let Some(me) = current_user() else {
         return;
      };
      let options = Options::load();
      let Some((guild, body)) = STATE.with_borrow_mut(|state| {
         let changes = state.calls.apply(payload);
         let mine = changes.into_iter().find(|change| change.user == me)?;
         let Some(after) = mine.after else {
            // Leaving, or being disconnected, ends the pin.
            state.pinned = None;
            return None;
         };
         // A pin only holds inside its server.
         let same_server = mine.before.is_some_and(|before| before.guild == after.guild);
         let body = undo(after, state.pinned.filter(|_| same_server), &options)?;
         if now().saturating_sub(state.last) < COOLDOWN_MS {
            return None;
         }
         state.last = now();
         Some((after.guild?, body))
      }) else {
         return;
      };
      match member::edit_member(guild, me, &body).await {
         Ok(()) => toast("Undid a change to your voice state"),
         Err(status) => toast(&format!("Could not undo it: {}", member::why(status))),
      }
   }
}
