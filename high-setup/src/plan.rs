//! What to install and where.

use std::{
   collections::BTreeSet,
   fs,
   path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug)]
pub struct Install {
   /// What the launcher is told: the folder Discord's updater manages.
   pub root: PathBuf,
   /// The build that starts.
   pub dir: PathBuf,
   pub data: PathBuf,
   pub version: String,
}

/// The Discord to use: `asked`, else Stable, PTB, Canary, in that order.
/// Only installs whose newest build is Phoenix count.
pub fn find(local: &Path, asked: Option<&Path>) -> Result<Install> {
   let roots = match asked {
      Some(dir) => vec![dir.to_owned()],
      None => ["Discord", "DiscordPTB", "DiscordCanary"].map(|name| local.join(name)).to_vec(),
   };
   roots.iter().find_map(|root| install(root)).ok_or_else(|| {
      "no Discord Phoenix found. Pass its folder with --discord <folder>".to_owned()
   })
}

fn install(root: &Path) -> Option<Install> {
   if !root.join("Update.exe").is_file() {
      return None;
   }
   let (_, version, dir) = fs::read_dir(root)
      .ok()?
      .flatten()
      .filter_map(|entry| {
         let name = entry.file_name().into_string().ok()?;
         let version = name.strip_prefix("phoenix-")?;
         let parts: Vec<u32> = version.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
         let holds_client = fs::read_dir(entry.path()).ok()?.flatten().any(|file| {
            let name = file.file_name().to_string_lossy().to_lowercase();
            matches!(name.as_str(), "discord.exe" | "discordptb.exe" | "discordcanary.exe")
         });
         holds_client.then(|| (parts, version.to_owned(), entry.path()))
      })
      .max()?;
   // Newer builds move `<root>\phoenix` to `<root>-PhoenixData` themselves.
   let mut moved = root.file_name()?.to_owned();
   moved.push("-PhoenixData");
   let moved = root.with_file_name(moved);
   let data = if moved.is_dir() { moved } else { root.join("phoenix") };
   Some(Install { root: root.to_owned(), dir, data, version })
}

/// The Discord high starts: the one found, or the build high keeps for itself
/// when Discord has updated past what `pins` knows. That one uses the same
/// data, so the plugins are in the same place.
pub fn starts(local: &Path, install: &Install, pins: &Value, asked: bool) -> PathBuf {
   let kept = local.join("DiscordPhoenix");
   let own = !asked && install.root == local.join("Discord") && !tested(pins, &install.version);
   if own && kept.join("app").join("Discord.exe").is_file() { kept } else { install.root.clone() }
}

/// Whether `pins`, a `discord.json`, was made with this Windows build.
pub fn tested(pins: &Value, version: &str) -> bool {
   let pin = &pins["distros"]["windows-x86_64"];
   [&pin["version"], &pin["previous"]["version"]].iter().any(|tested| tested.as_str() == Some(version))
}

/// A plugin name that is safe as a file name.
pub fn plain(name: &str) -> bool {
   !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The file that says which plugins this program placed.
pub fn record(names: &BTreeSet<String>) -> String {
   names.iter().map(|name| format!("{name}\n")).collect()
}

/// `plugins.json` with `fresh` turned off, keeping every choice made before.
pub fn turn_off(saved: Option<&str>, fresh: &BTreeSet<String>) -> Result<String> {
   let mut choices: Map<String, Value> = match saved {
      Some(text) => serde_json::from_str(text)
         .map_err(|err| format!("plugins.json is damaged, so nothing was changed: {err}"))?,
      None => Map::new(),
   };
   let names = |choices: &Map<String, Value>, key: &str| -> BTreeSet<String> {
      let list = choices.get(key).and_then(Value::as_array);
      list.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
   };
   let enabled = names(&choices, "enabled");
   let mut disabled = names(&choices, "disabled");
   disabled.extend(fresh.difference(&enabled).cloned());
   choices.insert("disabled".to_owned(), json!(disabled));
   Ok(Value::Object(choices).to_string())
}

#[cfg(test)]
mod tests {
   use super::*;

   fn set(names: &[&str]) -> BTreeSet<String> {
      names.iter().map(|&name| name.to_owned()).collect()
   }

   #[test]
   fn new_plugins_start_off_and_old_choices_stay() {
      let saved = r#"{"disabled":["a"],"enabled":["b"],"settings":{"b":{"x":true}},"staff":true}"#;
      let text = turn_off(Some(saved), &set(&["b", "c"])).unwrap();
      let value: Value = serde_json::from_str(&text).unwrap();
      assert_eq!(value["disabled"], json!(["a", "c"]));
      assert_eq!(value["enabled"], json!(["b"]));
      assert_eq!(value["settings"]["b"]["x"], json!(true));
      assert_eq!(value["staff"], json!(true));
      assert!(turn_off(Some("{oops"), &set(&["c"])).is_err());
      assert_eq!(turn_off(None, &set(&["c"])).unwrap(), r#"{"disabled":["c"]}"#);
   }

   #[test]
   fn knows_the_tested_builds() {
      let pins = json!({"distros": {"windows-x86_64": {"version": "2", "previous": {"version": "1"}}}});
      assert!(tested(&pins, "2") && tested(&pins, "1") && !tested(&pins, "3") && !tested(&json!({}), "2"));
   }

   #[test]
   fn starts_the_kept_build_only_for_an_untested_one() {
      let local = std::env::temp_dir().join(format!("high-setup-kept-{}", std::process::id()));
      let pins = json!({"distros": {"windows-x86_64": {"version": "2.0.1"}}});
      let root = local.join("Discord");
      let of = |version: &str| Install {
         root: root.clone(), dir: root.clone(), data: root.join("phoenix"), version: version.to_owned(),
      };
      assert_eq!(starts(&local, &of("2.0.2"), &pins, false), root);
      let kept = local.join("DiscordPhoenix");
      fs::create_dir_all(kept.join("app")).unwrap();
      fs::write(kept.join("app").join("Discord.exe"), []).unwrap();
      assert_eq!(starts(&local, &of("2.0.2"), &pins, false), kept);
      assert_eq!(starts(&local, &of("2.0.1"), &pins, false), root);
      assert_eq!(starts(&local, &of("2.0.2"), &pins, true), root);
      fs::remove_dir_all(local).unwrap();
   }

   #[test]
   fn finds_the_newest_build_and_its_data() {
      let local = std::env::temp_dir().join(format!("phoenix-setup-test-{}", std::process::id()));
      let root = local.join("Discord");
      for version in ["2.0.99", "2.0.100"] {
         let dir = root.join(format!("phoenix-{version}"));
         fs::create_dir_all(&dir).unwrap();
         fs::write(dir.join("Discord.exe"), []).unwrap();
      }
      assert!(find(&local, None).is_err());
      fs::write(root.join("Update.exe"), []).unwrap();
      let found = find(&local, None).unwrap();
      assert_eq!((found.version.as_str(), found.data), ("2.0.100", root.join("phoenix")));
      fs::create_dir_all(local.join("Discord-PhoenixData")).unwrap();
      assert_eq!(find(&local, None).unwrap().data, local.join("Discord-PhoenixData"));
      fs::remove_dir_all(local).unwrap();
   }
}
