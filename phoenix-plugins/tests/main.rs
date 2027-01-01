mod quick_reply;
mod replace_google_search;
mod whos_watching;
mod custom_rpc;
mod auto_dnd_while_playing;
mod ignore_activities;
mod custom_user_colors;
mod irc_colors;
mod user_messages_pronouns;
mod show_badges_in_chat;
mod home_typing;
mod hide_dms_while_sharing;
mod i_remember_you;
mod spotify_controls;
mod spotify_share_commands;
mod show_connections;
mod mutual_group_dms;
mod message_link_embeds;
mod message_click_actions;
mod jump_to_top;
mod pause_invites_forever;
mod greet_sticker_picker;
mod one_ping_per_dm;
mod i_love_spam;
mod force_owner_crown;
mod reply_timestamp;
mod follow_user;
mod client_theme;
mod show_hidden_channels;
mod vc_narrator;
mod better_microphone;
mod high_audio;
mod friend_invites;
mod expression_manager;
mod reveal_all_spoilers;
mod unindent;
mod voice_download;
mod direct_file_download;
mod copy_file_contents;
mod copy_emoji_markdown;
mod copy_user_mention;
mod dont_control_me;
mod fake_deafen;
mod pull_user;
mod voice_blacklist;
mod voice_chat_utilities;

use plugin_harness::App;

pub const GUILD: u64 = 500;

pub fn voice(app: &App, user: u64, channel: Option<u64>, extra: &str) {
   let channel = channel.map_or("null".to_owned(), |id| format!("\"{id}\""));
   let frame = format!(
      r#"{{"t":"VOICE_STATE_UPDATE","d":{{"guild_id":"{GUILD}","channel_id":{channel},"user_id":"{user}","session_id":"s{user}","deaf":false,"mute":false,"self_deaf":false,"self_mute":false,"self_video":false,"suppress":false,"request_to_speak_timestamp":null{extra}}}}}"#
   );
   assert!(app.session().receive(&frame).expect("the plugin settles"), "event refused");
}

/// Each request to Discord with its body.
pub fn sent(app: &App) -> Vec<String> {
   app.session()
      .trace()
      .into_iter()
      .filter_map(|line| line.strip_prefix("discord ").map(str::to_owned))
      .collect()
}

pub fn allow(app: &App, user: u64, status: u16) {
   app.reply(
      plugin_harness::Api::Other {
         method: plugin_harness::Method::Patch,
         path:   format!("/guilds/{GUILD}/members/{user}"),
      },
      status,
   );
}

/// Delivers gateway event `name` with `d`.
pub fn event(app: &App, name: &str, d: &str) {
   let frame = format!(r#"{{"t":"{name}","d":{d}}}"#);
   assert!(app.session().receive(&frame).expect("the plugin settles"), "event refused");
}

/// Answers `method path` with `body`.
pub fn answer(app: &App, method: plugin_harness::Method, path: &str, body: &serde_json::Value) {
   app.reply_with(plugin_harness::Api::Other { method, path: path.to_owned() }, 200, body);
}

/// The first trace line starting with `start`.
pub fn traced(app: &App, start: &str) -> Option<String> {
   app.session().trace().into_iter().rev().find(|line| line.starts_with(start))
}

/// The handle after `start` in the trace, such as a shortcut's.
pub fn handle(line: &str, start: &str) -> u64 {
   let digits: String = line[start.len()..].chars().take_while(char::is_ascii_digit).collect();
   digits.parse().expect("a handle")
}

/// Opens the plugin's profile tab on `user` and returns what it showed.
pub fn tab(app: &App, user: u64) -> String {
   let added = traced(app, "tab_added").expect("a tab");
   let at = added.find("id: ").expect("an id");
   phoenix_runtime::wasm_tab_opened(handle(&added[at..], "id: "), user);
   app.elapse(std::time::Duration::from_millis(200));
   traced(app, "show_tab").unwrap_or_else(|| panic!("nothing shown: {:?}", app.toasts()))
}

pub const SONG: &str = r#"[{"session_id":"a","status":"online","activities":[{"name":"Spotify","type":2,"sync_id":"tr4ck","details":"Song","state":"One; Two","assets":{"large_image":"spotify:c0ver"},"timestamps":{"start":1000,"end":181000},"metadata":{"album_id":"alb","artist_ids":["art"]}}]}]"#;

/// A presence frame with `activities` and `status`, as the plugins leave it.
pub fn presence(activities: &str, status: &str) -> serde_json::Value {
   let frame = format!(r#"{{"op":3,"d":{{"status":"{status}","since":0,"activities":{activities},"afk":false}}}}"#);
   let left = match phoenix_runtime::gateway::observe_send(&frame) {
      phoenix_runtime::gateway::SendAction::Replace(new) => new,
      _ => frame,
   };
   serde_json::from_str::<serde_json::Value>(&left).expect("a frame")["d"].take()
}
