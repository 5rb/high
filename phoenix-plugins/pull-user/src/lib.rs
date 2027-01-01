//! Port of PullUser by viciouscal.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/pulluser

#[path = "../../shared/member.rs"]
mod member;
#[path = "../../shared/voice.rs"]
mod voice;

use std::{
   cell::RefCell,
   collections::BTreeSet,
};

use sunbird::plugin::{
   gateway::{
      Payload,
      Subscription,
   },
   host::current_user,
   ui::{
      Action,
      Choice,
      MenuAction,
      MenuTarget,
      add_menu_action,
      toast,
   },
};

#[derive(Default)]
struct State {
   calls:  voice::Calls,
   /// Forgotten when Discord closes, as in the original.
   pulled: BTreeSet<u64>,
   held:   Option<(Action, Vec<Subscription>)>,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

struct PullUser;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_write],
   platform: "desktop",
   description: "Moves the people you pick along with you when you switch voice channels. Needs the Move Members permission",
   version: "0.1.0",
   author: "viciouscal",
)]
impl Plugin for PullUser {
   async fn init() -> Result<(), String> {
      let hooks = voice::watch(0)?;
      let action = add_menu_action(0, MenuTarget::User, &MenuAction {
         row:         Choice {
            label:  "Pull With Me (on/off)".to_owned(),
            icon:   None,
            danger: false,
         },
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
      let added = STATE.with_borrow_mut(|state| {
         let added = state.pulled.insert(id);
         if !added {
            state.pulled.remove(&id);
         }
         added
      });
      toast(if added {
         "They will move with you"
      } else {
         "They will no longer move with you"
      });
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      let me = current_user();
      let (guild, channel, users) = {
         let Some(pull) = STATE.with_borrow_mut(|state| {
            let changes = state.calls.apply(payload);
            // Only a move of your own pulls anyone.
            let mine = changes.iter().find(|change| Some(change.user) == me)?;
            let after = mine.after?;
            if mine.before.map(|call| call.channel) == Some(after.channel) {
               return None;
            }
            let guild = after.guild?;
            let users = state
               .pulled
               .iter()
               .copied()
               .filter(|&user| {
                  state
                     .calls
                     .get(user)
                     .is_some_and(|call| call.guild == Some(guild) && call.channel != after.channel)
               })
               .collect::<Vec<_>>();
            Some((guild, after.channel, users))
         }) else {
            return;
         };
         pull
      };
      let body = format!(r#"{{"channel_id":"{channel}"}}"#);
      for user in users {
         if let Err(status) = member::edit_member(guild, user, &body).await {
            toast(&format!("Could not pull them: {}", member::why(status)));
            break;
         }
      }
   }
}
