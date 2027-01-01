use plugin_harness::scenario;
use crate::event;
scenario!(keeps_people_i_talked_with, |app| {
   let me = app.me();
   let say = |author: u64, name: &str, extra: &str| event(app, "MESSAGE_CREATE", &format!(
      r#"{{"id":"900","channel_id":"1","content":"hi","timestamp":"2026-01-01T00:00:00.000000+00:00","author":{{"id":"{author}","username":"{name}"}}{extra}}}"#));
   say(50, "friend", r#","mentions":[]"#);
   say(51, "stranger", r#","guild_id":"7","mentions":[]"#);
   say(52, "caller", &format!(r#","guild_id":"7","mentions":[{{"id":"{me}","username":"me"}}]"#));
   say(me, "me", r#","guild_id":"7","mentions":[{"id":"53","username":"answered"},{"id":"54","username":"bot","bot":true}]"#);
   app.restart();
   drop(app.command("remembered", ""));
   let page = app.page();
   let texts = page.texts().join("\n");
   assert_eq!(page.texts().len(), 3, "{texts}");
   assert!(["friend", "caller", "answered"].iter().all(|name| texts.contains(name)), "{texts}");
   page.press(0);
   assert_eq!(app.copied()[0].lines().count(), 3);
});
