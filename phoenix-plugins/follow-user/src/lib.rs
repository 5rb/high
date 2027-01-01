//! Port of FollowUser by D3SOX.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/FollowUser
//!
//! Plugins cannot join a voice channel, so unlike the original this moves you
//! from one call to another, which needs the Move Members permission.

#[path = "../../shared/member.rs"]
mod member;
#[path = "../../shared/voice.rs"]
mod voice;

use std::cell::RefCell;

use sunbird::plugin::{
   discord_write::{VoiceAction, voice as act},
   gateway::{Payload, Subscription},
   host::current_user,
   ui::{Action, Choice, MenuAction, MenuTarget, add_menu_action, toast},
};

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "executeOnFollow", title = "Go to them when you start following", default = true)]
   at_once: bool,
   #[setting(key = "followLeave", title = "Leave when they leave", default = false)]
   leave:   bool,
   #[setting(key = "autoMoveBack", title = "Go back to them when someone moves you", default = false)]
   back:    bool,
}

#[derive(Default)]
struct State {
   calls:    voice::Calls,
   followed: Option<u64>,
   held:     Option<(Action, Vec<Subscription>)>,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

/// Moves you to the followed person, if both are in calls of one server.
async fn go() {
   let Some(me) = current_user() else { return };
   let calls = STATE.with_borrow(|state| (state.calls.get(me), state.followed.and_then(|user| state.calls.get(user))));
   let (mine, Some(theirs)) = calls else { return };
   let Some(mine) = mine else { return toast("Join a voice channel first, then you will follow them") };
   if mine.channel == theirs.channel {
      return;
   }
   let Some(guild) = theirs.guild.filter(|_| mine.guild == theirs.guild) else {
      return toast("They are in a call of another server");
   };
   let body = format!(r#"{{"channel_id":"{}"}}"#, theirs.channel);
   if let Err(status) = member::edit_member(guild, me, &body).await {
      toast(&format!("Could not follow them: {}", member::why(status)));
   }
}

struct FollowUser;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_write],
   platform: "desktop",
   settings: Options,
   description: "Keeps you in the same voice channel as someone, from the menu on them. Needs the Move Members permission, and you in a call already",
   version: "0.1.0",
   author: "D3SOX, viciouscal",
)]
impl Plugin for FollowUser {
   async fn init() -> Result<(), String> {
      let hooks = voice::watch(0)?;
      let action = add_menu_action(0, MenuTarget::User, &MenuAction {
         row:         Choice { label: "Follow (on/off)".to_owned(), icon: None, danger: false },
         priority:    0,
         conditional: true,
         children:    vec![],
      })?;
      STATE.with_borrow_mut(|state| state.held = Some((action, hooks)));
      Ok(())
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, id: u64) -> bool {
      current_user() != Some(id)
   }

   async fn menu_action(_tag: u32, _child: Option<u32>, _target: MenuTarget, id: u64) {
      let on = STATE.with_borrow_mut(|state| {
         state.followed = (state.followed != Some(id)).then_some(id);
         state.followed.is_some()
      });
      toast(if on { "Following them" } else { "No longer following them" });
      if on && Options::load().at_once {
         go().await;
      }
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      let options = Options::load();
      let me = current_user();
      let mut follow = false;
      let mut leave = false;
      STATE.with_borrow_mut(|state| {
         for change in state.calls.apply(payload) {
            let from = change.before.map(|call| call.channel);
            let to = change.after.map(|call| call.channel);
            if from == to {
               continue;
            }
            if state.followed == Some(change.user) {
               follow |= to.is_some();
               let mine = me.and_then(|me| state.calls.get(me)).map(|call| call.channel);
               leave |= options.leave && to.is_none() && mine.is_some() && mine == from;
            } else if Some(change.user) == me && state.followed.is_some() {
               follow |= options.back && from.is_some() && to.is_some();
            }
         }
         // Only while you are in a call, so nothing pops up otherwise.
         follow &= me.and_then(|me| state.calls.get(me)).is_some();
      });
      if follow {
         go().await;
      } else if leave && act(VoiceAction::Leave).await.is_err() {
         toast("Could not leave the call");
      }
   }
}
