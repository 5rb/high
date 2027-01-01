//! Port of VoiceChatUtilities by D3SOX.
//! https://github.com/viciouscal/Vencord/tree/main/src/plugins/vcvoiceChatUtilities

#[path = "../../shared/member.rs"]
mod member;
#[path = "../../shared/voice.rs"]
mod voice;

use std::cell::{
   Cell,
   RefCell,
};

use sunbird::plugin::{
   gateway::{
      Payload,
      Subscription,
   },
   host::{
      current_user,
      sleep,
   },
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
      key = "waitAfter",
      title = "Actions before a pause",
      description = "How many people to change before waiting, so Discord does not rate limit you",
      default = 5.0
   )]
   wait_after:   f64,
   #[setting(
      key = "waitSeconds",
      title = "Pause length (seconds)",
      description = "How long each pause is",
      default = 2.0
   )]
   wait_seconds: f64,
}

const ROWS: [(&str, bool); 6] = [
   ("Mute all", false),
   ("Unmute all", false),
   ("Deafen all", false),
   ("Undeafen all", false),
   ("Move all to my channel", false),
   ("Disconnect all", true),
];

thread_local! {
   static CALLS: RefCell<voice::Calls> = RefCell::default();
   static HELD: RefCell<Option<(Action, Vec<Subscription>)>> = const { RefCell::new(None) };
   static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// The request body for row `child`, or why there is none.
fn body(child: u32, channel: u64) -> Result<String, &'static str> {
   Ok(match child {
      0 => r#"{"mute":true}"#.to_owned(),
      1 => r#"{"mute":false}"#.to_owned(),
      2 => r#"{"deaf":true}"#.to_owned(),
      3 => r#"{"deaf":false}"#.to_owned(),
      4 => {
         let mine = current_user()
            .and_then(|me| CALLS.with_borrow(|calls| calls.get(me)))
            .ok_or("Join a voice channel first")?;
         if mine.channel == channel {
            return Err("You are already in that channel");
         }
         format!(r#"{{"channel_id":"{}"}}"#, mine.channel)
      },
      5 => r#"{"channel_id":null}"#.to_owned(),
      _ => return Err("Unknown action"),
   })
}

struct VoiceChatUtilities;

#[sunbird_sdk::plugin(
   grants: [gateway, discord_write],
   platform: "desktop",
   settings: Options,
   description: "Mutes, deafens, moves or disconnects everyone in a voice channel, from the channel's menu",
   version: "0.1.0",
   author: "D3SOX, viciouscal",
)]
impl Plugin for VoiceChatUtilities {
   async fn init() -> Result<(), String> {
      let hooks = voice::watch(0)?;
      let action = add_menu_action(0, MenuTarget::Channel, &MenuAction {
         row:         Choice {
            label:  "Voice Tools".to_owned(),
            icon:   None,
            danger: false,
         },
         priority:    0,
         conditional: true,
         children:    ROWS
            .iter()
            .map(|&(label, danger)| Choice {
               label: label.to_owned(),
               icon: None,
               danger,
            })
            .collect(),
      })?;
      HELD.set(Some((action, hooks)));
      Ok(())
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      CALLS.with_borrow_mut(|calls| calls.apply(payload));
   }

   fn menu_action_visible(_tag: u32, _target: MenuTarget, id: u64) -> bool {
      CALLS.with_borrow(|calls| !calls.in_channel(id).is_empty())
   }

   async fn menu_action(_tag: u32, child: Option<u32>, _target: MenuTarget, channel: u64) {
      let Some(child) = child else {
         return;
      };
      let body = match body(child, channel) {
         Ok(body) => body,
         Err(why) => return toast(why),
      };
      let me = current_user();
      let people = CALLS.with_borrow(|calls| {
         calls
            .in_channel(channel)
            .into_iter()
            .filter(|&user| Some(user) != me)
            .filter_map(|user| Some((user, calls.get(user)?.guild?)))
            .collect::<Vec<_>>()
      });
      if people.is_empty() {
         return toast("No one else is in that channel");
      }
      if BUSY.replace(true) {
         return toast("Still working on the last action");
      }

      let options = Options::load();
      let every = options.wait_after.clamp(1.0, 20.0) as usize;
      let pause = (options.wait_seconds.clamp(1.0, 10.0) * 1000.0) as u32;
      let total = people.len();
      let mut done = 0;
      let mut failed = None;
      for (at, (user, guild)) in people.into_iter().enumerate() {
         if at > 0 && at % every == 0 {
            sleep(pause).await;
         }
         match member::edit_member(guild, user, &body).await {
            Ok(()) => done += 1,
            // Everyone after would fail the same way.
            Err(status @ (0 | 403 | 429)) => {
               failed = Some(status);
               break;
            },
            Err(status) => failed = Some(status),
         }
      }
      BUSY.set(false);
      let label = ROWS[child as usize].0;
      toast(&match failed {
         None => format!("{label}: done for {done}"),
         Some(status) => format!("{label}: {done} of {total}, {}", member::why(status)),
      });
   }
}
