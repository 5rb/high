//! Discord's own Stable, PTB and Canary installs on Windows, shared by the
//! launcher, `crates/loader` and `crates/runtime-desktop` (which include this
//! file), so all three pick the same install and the same Sunbird home.
//!
//! Discord's updater unpacks each build into `<root>\phoenix-<version>` beside
//! `<root>\Update.exe`. Phoenix keeps that install's data in `<root>\phoenix`
//! (it sets `LIBDISCORD_DATA_DIR` there when unset), and newer builds in
//! `<root>-PhoenixData` beside it.

use std::path::{
   Path,
   PathBuf,
};

/// Prefix of the build folders Discord's updater unpacks.
const BUILD_PREFIX: &str = "phoenix-";

/// The version in a build folder's name, `phoenix-2.0.101223`.
pub fn build_version(name: &str) -> Option<Vec<u32>> {
   name
      .strip_prefix(BUILD_PREFIX)?
      .split('.')
      .map(|part| part.parse().ok())
      .collect()
}

/// The channel install holding `build` when Discord's updater manages it.
/// The versioned name and the updater beside it mark one, so a lone folder
/// named like a build is not one.
pub fn root(build: &Path) -> Option<&Path> {
   build_version(build.file_name()?.to_str()?)?;
   build
      .parent()
      .filter(|root| root.join("Update.exe").is_file())
}

/// Phoenix's data folder for `build`, the parent of Sunbird's home.
pub fn data_dir(build: &Path) -> Option<PathBuf> {
   data_of(root(build)?)
}

/// The data folder of the channel install at `root`. Newer builds move
/// `<root>\phoenix` into `<root>-PhoenixData` on each start, and set it aside
/// as `<root>-PhoenixData.unmerged-<n>` when a `sunbird` folder is already
/// there.
fn data_of(root: &Path) -> Option<PathBuf> {
   let mut name = root.file_name()?.to_os_string();
   name.push("-PhoenixData");
   let moved = root.with_file_name(name);
   Some(if moved.is_dir() { moved } else { root.join("phoenix") })
}

/// Phoenix's data folder for a `build` in any place. A channel's build that
/// high unpacked into `DiscordPhoenix\app` still keeps its data with that
/// channel's install (2.0.101989 does), once there is any. Without this high
/// started there with none of the user's plugins.
#[allow(dead_code, reason = "not every crate that includes this file asks")]
pub fn any_data_dir(local: &Path, build: &Path) -> PathBuf {
   data_dir(build)
      .or_else(|| {
         let packaging = std::fs::read_to_string(build.join("discord-packaging.json")).ok()?;
         let value = packaging.split_once("\"channel\"")?.1.split('"').nth(1)?;
         let name = match value {
            "stable" => "Discord",
            "ptb" => "DiscordPTB",
            "canary" => "DiscordCanary",
            _ => return None,
         };
         data_of(&local.join(name)).filter(|data| data.join("store").is_dir())
      })
      .unwrap_or_else(|| local.join("DiscordPhoenix"))
}
