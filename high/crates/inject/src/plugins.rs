//! The plugins this launcher carries, so that high arrives with them however
//! someone gets it, even as a bare `high.exe`.
//!
//! They go into the home the loader reads, each turned off until the user
//! turns it on. Later starts leave them alone until a launcher with other
//! plugins comes, and one the user removed stays removed.

use std::{
   collections::BTreeSet,
   fs,
   io::{
      self,
      Read as _,
   },
   path::Path,
};

use serde_json::{
   Map,
   Value,
};
use sha2::{
   Digest as _,
   Sha256,
};

// `PLUGINS`, and `LIBRARIES`: the native code some of them load. Each is the
// name and size of a file in `BUNDLE`, in order.
include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
const BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundle.xz"));

/// The names placed, one a line, shared with high-setup.
const RECORD: &str = "high-setup.txt";
/// The hash of the bundle placed last.
const STAMP: &str = "high-plugins.txt";

type Files = Vec<(String, Vec<u8>)>;

fn hash(bytes: &[u8]) -> String {
   Sha256::digest(bytes)
      .iter()
      .map(|byte| format!("{byte:02x}"))
      .collect()
}

fn unpack() -> io::Result<(Files, Files)> {
   let mut bundle = lzma_rust2::XzReader::new(BUNDLE, false);
   let mut files = |list: &[(&str, usize)]| -> io::Result<Files> {
      list
         .iter()
         .map(|&(name, size)| {
            let mut bytes = vec![0; size];
            bundle.read_exact(&mut bytes)?;
            Ok((name.to_owned(), bytes))
         })
         .collect()
   };
   let unpacked = (files(PLUGINS)?, files(LIBRARIES)?);
   // Reading to the end checks the whole bundle.
   if bundle.read(&mut [0])? == 0 {
      Ok(unpacked)
   } else {
      Err(io::ErrorKind::InvalidData.into())
   }
}

/// Puts the plugins into `home`, unless this very bundle is there already.
/// Discord must not run: high would write over `plugins.json`.
pub fn place(home: &Path) -> io::Result<()> {
   if PLUGINS.is_empty() {
      return Ok(());
   }
   let stamp = hash(BUNDLE);
   if fs::read_to_string(home.join(STAMP)).is_ok_and(|have| have == stamp) {
      return Ok(());
   }
   let (plugins, libraries) = unpack()?;
   place_files(home, &plugins, &libraries)?;
   write(&home.join(STAMP), stamp.as_bytes())
}

fn place_files(home: &Path, plugins: &Files, libraries: &Files) -> io::Result<()> {
   let dir = home.join("plugins");
   let native = home.join("native");
   fs::create_dir_all(&dir)?;
   fs::create_dir_all(&native)?;
   let mut record: BTreeSet<String> = read_optional(&home.join(RECORD))?
      .unwrap_or_default()
      .lines()
      .map(str::to_owned)
      .collect();
   let file = |name: &str| dir.join(format!("{name}.wasm"));
   let there = |name: &str| file(name).exists();
   let removed = |name: &String| record.contains(name) && !there(name);
   let wanted: Files = plugins
      .iter()
      .filter(|(name, _)| !removed(name))
      .cloned()
      .collect();
   let fresh: Vec<&str> = wanted
      .iter()
      .map(|(name, _)| name.as_str())
      .filter(|name| !there(name))
      .collect();
   // Before the plugins, so that none of them can start by itself.
   let choices = home.join("plugins.json");
   let saved = read_optional(&choices)?;
   write(&choices, turn_off(saved.as_deref(), &fresh)?.as_bytes())?;
   for (_, bytes) in libraries {
      write(&native.join(format!("{}.dll", hash(bytes))), bytes)?;
   }
   for (name, bytes) in &wanted {
      write(&file(name), bytes)?;
   }
   record.extend(plugins.iter().map(|(name, _)| name.clone()));
   let record: String = record.iter().map(|name| format!("{name}\n")).collect();
   write(&home.join(RECORD), record.as_bytes())
}

/// `plugins.json` with `fresh` turned off, keeping every choice made before.
fn turn_off(saved: Option<&str>, fresh: &[&str]) -> io::Result<String> {
   let mut choices: Map<String, Value> = saved.map_or_else(|| Ok(Map::new()), serde_json::from_str)?;
   let names = |key: &str| -> BTreeSet<String> {
      let list = choices.get(key).and_then(Value::as_array);
      list
         .into_iter()
         .flatten()
         .filter_map(Value::as_str)
         .map(str::to_owned)
         .collect()
   };
   let enabled = names("enabled");
   let mut disabled = names("disabled");
   disabled.extend(
      fresh
         .iter()
         .filter(|name| !enabled.contains(**name))
         .map(|&name| name.to_owned()),
   );
   choices.insert("disabled".to_owned(), disabled.into_iter().collect());
   Ok(Value::Object(choices).to_string())
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
   match fs::read_to_string(path) {
      Ok(text) => Ok(Some(text)),
      Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
      Err(err) => Err(err),
   }
}

/// Writes beside `path` first, so a stopped run never leaves half a file.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
   let mut fresh = path.as_os_str().to_owned();
   fresh.push(".new");
   fs::write(&fresh, bytes)?;
   fs::rename(&fresh, path)
}

#[cfg(test)]
mod tests {
   use super::*;

   fn files(list: &[(&str, &str)]) -> Files {
      list
         .iter()
         .map(|&(name, text)| (name.to_owned(), text.as_bytes().to_vec()))
         .collect()
   }

   #[test]
   fn a_new_computer_gets_every_plugin_turned_off() {
      let home = std::env::temp_dir().join(format!("high-carried-{}", std::process::id()));
      place(&home).unwrap();
      let count = fs::read_dir(home.join("plugins")).unwrap().count();
      assert_eq!(count, PLUGINS.len());
      if !PLUGINS.is_empty() {
         let choices: Value =
            serde_json::from_str(&fs::read_to_string(home.join("plugins.json")).unwrap()).unwrap();
         assert_eq!(choices["disabled"].as_array().unwrap().len(), PLUGINS.len());
         // The same launcher again changes nothing.
         fs::remove_file(home.join("plugins.json")).unwrap();
         place(&home).unwrap();
         assert!(!home.join("plugins.json").exists());
      }
      fs::remove_dir_all(&home).unwrap();
   }

   #[test]
   fn an_update_keeps_the_users_choices() {
      let home = std::env::temp_dir().join(format!("high-choices-{}", std::process::id()));
      place_files(&home, &files(&[("a", "1"), ("b", "1")]), &files(&[("n", "x")])).unwrap();
      fs::write(home.join("plugins.json"), r#"{"disabled":["b"],"settings":{"a":{"k":1}}}"#).unwrap();
      fs::remove_file(home.join("plugins/b.wasm")).unwrap();
      fs::write(home.join("plugins/mine.wasm"), "mine").unwrap();
      place_files(&home, &files(&[("a", "2"), ("b", "2"), ("c", "2")]), &Vec::new()).unwrap();
      let read = |name: &str| fs::read_to_string(home.join(name)).ok();
      assert_eq!(read("plugins/a.wasm").as_deref(), Some("2"));
      assert_eq!(read("plugins/b.wasm"), None);
      assert_eq!(read("plugins/mine.wasm").as_deref(), Some("mine"));
      let choices: Value = serde_json::from_str(&read("plugins.json").unwrap()).unwrap();
      assert_eq!(
         choices,
         serde_json::json!({ "disabled": ["b", "c"], "settings": { "a": { "k": 1 } } })
      );
      fs::remove_dir_all(&home).unwrap();
   }
}
