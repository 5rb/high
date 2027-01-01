//! Port of VoiceChannelBlacklist by viciouscal.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/voicechannelblacklist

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
   storage,
   ui::{
      Action,
      Choice,
      MenuAction,
      MenuTarget,
      add_menu_action,
      toast,
   },
};

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "disconnectUser",
      title = "Disconnect them",
      description = "When they join a channel you blocked them from",
      default = true
   )]
   disconnect: bool,
   #[setting(
      key = "muteUser",
      title = "Server mute them",
      description = "Stays on in the whole server until someone unmutes them",
      default = false
   )]
   mute:       bool,
   #[setting(
      key = "deafenUser",
      title = "Server deafen them",
      description = "Stays on in the whole server until someone undeafens them",
      default = false
   )]
   deafen:     bool,
}

#[derive(Clone, Copy, sunbird_sdk::Tag)]
enum Hook {
   Voice,
   Person,
   Channel,
}

const STORED: &str = "blocked";

#[derive(Default)]
struct State {
   calls:   voice::Calls,
   /// Pairs of a person and a channel.
   blocked: BTreeSet<(u64, u64)>,
   held:    Option<(Vec<Action>, Vec<Subscription>)>,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

/// `"user:channel,user:channel"`, a JSON string.
fn load() -> BTreeSet<(u64, u64)> {
   storage::get(STORED)
      .unwrap_or_default()
      .trim_matches('"')
      .split(',')
      .filter_map(|pair| {
         let (user, channel) = pair.split_once(':')?;
         Some((user.parse().ok()?, channel.parse().ok()?))
      })
      .collect()
}

fn save(blocked: &BTreeSet<(u64, u64)>) {
   let pairs = blocked
      .iter()
      .map(|(user, channel)| format!("{user}:{channel}"))
      .collect::<Vec<_>>();
   if storage::set(STORED, &format!("\"{}\"", pairs.join(","))).is_err() {
      toast("The voice blacklist could not be saved");
   }
}

async fn enforce(guild: u64, user: u64) {
   let options = Options::load();
   let mut fields = Vec::new();
   if options.mute {
      fields.push(r#""mute":true"#);
   }
   if options.deafen {
      fields.push(r#""deaf":true"#);
   }
   if options.disconnect {
      fields.push(r#""channel_id":null"#);
   }
   if fields.is_empty() {
      return;
   }
   let body = format!("{{{}}}", fields.join(","));
   if let Err(status) = member::edit_member(guild, user, &body).await {
      toast(&format!("Voice blacklist: {}", member::why(status)));
   }
}

fn row(label: &str) -> MenuAction {
   MenuAction {
      row:         Choice {
         label:  label.to_owned(),
         icon:   None,
         danger: true,
      },
      priority:    0,
      conditional: true,
      children:    vec![],
   }
}

struct VoiceBlacklist;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_write],
   platform: "desktop",
   settings: Options,
   tags: Hook,
   description: "Keeps people you pick out of a voice channel. Needs the matching moderator permissions",
   version: "0.1.0",
   author: "viciouscal",
)]
impl Plugin for VoiceBlacklist {
   async fn init() -> Result<(), String> {
      let hooks = voice::watch(Hook::Voice.into())?;
      let actions = vec![
         add_menu_action(
            Hook::Person.into(),
            MenuTarget::User,
            &row("Block From Their Voice Channel (on/off)"),
         )?,
         add_menu_action(
            Hook::Channel.into(),
            MenuTarget::Channel,
            &row("Clear Voice Blacklist"),
         )?,
      ];
      STATE.with_borrow_mut(|state| {
         state.blocked = load();
         state.held = Some((actions, hooks));
      });
      Ok(())
   }

   fn menu_action_visible(tag: Hook, _target: MenuTarget, id: u64) -> bool {
      STATE.with_borrow(|state| match tag {
         Hook::Person => {
            current_user() != Some(id)
               && state.calls.get(id).is_some_and(|call| call.guild.is_some())
         },
         _ => state.blocked.iter().any(|&(_, channel)| channel == id),
      })
   }

   async fn menu_action(tag: Hook, _child: Option<u32>, _target: MenuTarget, id: u64) {
      if matches!(tag, Hook::Channel) {
         STATE.with_borrow_mut(|state| {
            state.blocked.retain(|&(_, channel)| channel != id);
            save(&state.blocked);
         });
         toast("Voice blacklist cleared for this channel");
         return;
      }
      let Some(call) = STATE.with_borrow(|state| state.calls.get(id)) else {
         return toast("They are no longer in a voice channel");
      };
      let Some(guild) = call.guild else {
         return;
      };
      let added = STATE.with_borrow_mut(|state| {
         let pair = (id, call.channel);
         let added = state.blocked.insert(pair);
         if !added {
            state.blocked.remove(&pair);
         }
         save(&state.blocked);
         added
      });
      if added {
         toast("Blocked from this voice channel");
         enforce(guild, id).await;
      } else {
         toast("No longer blocked from this voice channel");
      }
   }

   async fn gateway_event(_tag: Hook, payload: &Payload) {
      let joined = STATE.with_borrow_mut(|state| {
         state
            .calls
            .apply(payload)
            .into_iter()
            .filter_map(|change| {
               let after = change.after?;
               let moved = change.before.map(|call| call.channel) != Some(after.channel);
               (moved && state.blocked.contains(&(change.user, after.channel)))
                  .then_some((after.guild?, change.user))
            })
            .collect::<Vec<_>>()
      });
      for (guild, user) in joined {
         enforce(guild, user).await;
      }
   }
}
