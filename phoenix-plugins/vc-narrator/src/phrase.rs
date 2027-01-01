//! What the narrator says. Apart from the plugin so `native/tests` can run it.

/// Which message a move from one channel to another gets, and the channel it
/// names. `mine` is the channel you are in, `me` whether you moved.
pub fn moved(from: Option<u64>, to: Option<u64>, mine: Option<u64>, me: bool) -> Option<(&'static str, u64)> {
   if from == to || !me && (mine.is_none() || from != mine && to != mine) {
      return None;
   }
   match (from, to) {
      (Some(_), Some(to)) => Some(("move", to)),
      (None, Some(to)) => Some(("join", to)),
      (Some(from), None) => Some(("leave", from)),
      (None, None) => None,
   }
}

/// `text` without emojis and other marks a voice would spell out.
pub fn clean(text: &str, latin: bool) -> String {
   let kept = text.chars().filter(|&c| {
      let letter = if latin { c.is_alphabetic() && u32::from(c) < 0x250 } else { c.is_alphanumeric() };
      letter || c.is_numeric() || c.is_ascii_punctuation() || c == ' '
   });
   kept.collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Fills in the original's placeholders. An empty `user` is you.
pub fn fill(template: &str, user: &str, channel: &str, latin: bool) -> String {
   let or = |text: String, other: &str| if text.is_empty() { other.to_owned() } else { text };
   let user = if user.is_empty() { String::new() } else { or(clean(user, latin), "Someone") };
   let mut text = template.replace("{{CHANNEL}}", &or(clean(channel, latin), "channel"));
   for key in ["{{USER}}", "{{DISPLAY_NAME}}", "{{NICKNAME}}"] {
      text = text.replace(key, &user);
   }
   text.trim().to_owned()
}
