use plugin_harness::scenario;
use plugin_harness::Method;
use serde_json::json;
use crate::answer;
scenario!(opens_the_first_message, |app| {
   let channel = app.server().channel();
   answer(app, Method::Get, &format!("/channels/{}", channel.id()), &json!({ "guild_id": "7" }));
   app.channel_actions()[0].press(channel);
   assert_eq!(app.opened(), [format!("https://discord.com/channels/7/{}/0", channel.id())]);
});
