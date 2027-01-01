//! Runs the built program on a made-up Discord folder.

use std::{
   fs,
   path::{Path, PathBuf},
   process::Command,
};

struct Folder(PathBuf);

impl Drop for Folder {
   fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
   }
}

fn run(local: &Path, more: &[&str]) -> String {
   let output = Command::new(env!("CARGO_BIN_EXE_high-setup"))
      .args(["--files-only", "--local"])
      .arg(local)
      .args(more)
      .output()
      .unwrap();
   assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
   String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn drops_what_it_no_longer_has_and_keeps_the_rest() {
   let folder = Folder(std::env::temp_dir().join(format!("high-setup-places-{}", std::process::id())));
   let root = folder.0.join("Discord");
   let build = root.join("phoenix-2.0.101989");
   fs::create_dir_all(&build).unwrap();
   fs::write(root.join("Update.exe"), []).unwrap();
   fs::write(build.join("Discord.exe"), []).unwrap();
   let home = root.join("phoenix/sunbird");
   let plugins = home.join("plugins");
   fs::create_dir_all(&plugins).unwrap();
   for name in ["taptap", "canary", "mine", "fake-deafen"] {
      fs::write(plugins.join(format!("{name}.wasm")), "old").unwrap();
   }
   fs::write(home.join("high-setup.txt"), "taptap\nfake-deafen\n../../escape\n").unwrap();
   fs::write(home.join("phoenix-setup.txt"), "canary\n").unwrap();
   fs::write(home.join("plugins.json"), r#"{"enabled":["fake-deafen","mine"],"settings":{"mine":{"x":1}}}"#).unwrap();

   for round in 0..2 {
      let said = run(&folder.0, &[]);
      let has = |name: &str| plugins.join(format!("{name}.wasm")).exists();
      assert!(!has("taptap") && !has("canary"), "{said}");
      assert!(has("mine") && has("high-audio") && has("message-logger") && has("member-count"));
      assert!(has("better-microphone") && has("message-tags") && has("always-super"));
      assert!(has("vc-narrator") && has("client-theme") && has("custom-sounds"));
      assert_ne!(fs::read(plugins.join("fake-deafen.wasm")).unwrap(), b"old");
      let choices: serde_json::Value = serde_json::from_slice(&fs::read(home.join("plugins.json")).unwrap()).unwrap();
      assert_eq!(choices["enabled"], serde_json::json!(["fake-deafen", "mine"]));
      assert_eq!(choices["settings"]["mine"]["x"], 1);
      let off = choices["disabled"].as_array().unwrap();
      assert!(off.contains(&"high-audio".into()) && !off.contains(&"fake-deafen".into()));
      assert!(!home.join("phoenix-setup.txt").exists());
      // The library is where the plugin asks for it.
      let hash = include_str!("../../phoenix-plugins/high-audio/native.sha256").trim();
      let library = home.join("native").join(format!("{hash}.dll"));
      assert_eq!(fs::read(library).unwrap(), include_bytes!("../../phoenix-plugins/dist/high-audio.dll"), "round {round}");
      let hash = include_str!("../../phoenix-plugins/vc-narrator/native.sha256").trim();
      assert_eq!(
         fs::read(home.join("native").join(format!("{hash}.dll"))).unwrap(),
         include_bytes!("../../phoenix-plugins/dist/vc-narrator.dll")
      );
   }
   run(&folder.0, &["--uninstall"]);
   let left: Vec<_> = fs::read_dir(&plugins).unwrap().map(|entry| entry.unwrap().file_name()).collect();
   assert_eq!(left, ["mine.wasm"]);
   assert_eq!(fs::read_dir(home.join("native")).unwrap().count(), 0);
}
