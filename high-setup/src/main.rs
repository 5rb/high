//! Puts high and its plugins into Discord Phoenix in one run. Everything is
//! inside this program, so it downloads nothing. A plugin that is new arrives
//! turned off and is switched on in Discord under Settings > high.
//!
//! Discord's own files are never changed.

mod plan;

use std::{
   collections::BTreeSet,
   env, fs,
   io::Read as _,
   path::{Path, PathBuf},
   process::{Command, ExitCode},
};

use plan::{Install, Result};
use sha2::{Digest as _, Sha256};

// `PLUGINS`, and `LIBRARIES`: the native code some of them load. Each is the
// name and size of a file in `BUNDLE`, in order.
include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
const BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundle.xz"));

type Files = Vec<(&'static str, Vec<u8>)>;

/// The plugins and the libraries, unpacked.
fn unpack() -> Result<(Files, Files)> {
   let mut bundle = lzma_rust2::XzReader::new(BUNDLE, false);
   let mut files = |list: &[(&'static str, usize)]| -> Result<Files> {
      list
         .iter()
         .map(|&(name, size)| {
            let mut bytes = vec![0; size];
            bundle.read_exact(&mut bytes).map_err(|err| format!("this program is damaged: {name}: {err}"))?;
            Ok((name, bytes))
         })
         .collect()
   };
   let unpacked = (files(PLUGINS)?, files(LIBRARIES)?);
   // Reading to the end checks the whole bundle.
   match bundle.read(&mut [0]) {
      Ok(0) => Ok(unpacked),
      Ok(_) => Err("this program is damaged".into()),
      Err(err) => Err(format!("this program is damaged: {err}")),
   }
}

/// high's launcher, with its loader inside.
const HIGH: &[u8] = include_bytes!(env!("HIGH_EXE"));
const VERSION: &str = env!("HIGH_VERSION");
/// The Discord builds high is tested with.
const PINS: &str = include_str!("../../high/web/discord.json");
/// Which plugins this program put in place, so uninstalling removes only those.
const RECORD: &str = "high-setup.txt";

/// The same from this program's first name.
const OLD_RECORD: &str = "phoenix-setup.txt";

#[derive(Default)]
struct Options {
   uninstall: bool,
   /// Place the files without starting the launcher.
   files_only: bool,
   /// Stands in for `%LOCALAPPDATA%`.
   local: Option<PathBuf>,
   discord: Option<PathBuf>,
}

fn options() -> Result<Options> {
   let mut options = Options::default();
   let mut args = env::args().skip(1);
   while let Some(arg) = args.next() {
      let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
      match arg.as_str() {
         "--uninstall" => options.uninstall = true,
         "--files-only" => options.files_only = true,
         "--local" => options.local = Some(value()?.into()),
         "--discord" => options.discord = Some(value()?.into()),
         _ => return Err(format!("unknown option {arg}")),
      }
   }
   // The launcher works on the real folders, so a trial run never starts it.
   if options.local.is_some() && !options.files_only {
      return Err("--local needs --files-only".into());
   }
   Ok(options)
}

fn main() -> ExitCode {
   let result = options().and_then(|options| {
      if options.uninstall { uninstall(&options) } else { install(&options) }
   });
   let code = match result {
      Ok(()) => ExitCode::SUCCESS,
      Err(err) => {
         eprintln!("\nerror: {err}");
         ExitCode::FAILURE
      },
   };
   if env::args().len() == 1 {
      println!("\nPress Enter to close.");
      let _ = std::io::stdin().read_line(&mut String::new());
   }
   code
}

struct Paths {
   local: PathBuf,
   high: PathBuf,
   install: Install,
   /// high's data beside Discord's: `plugins/` and `plugins.json`.
   home: PathBuf,
}

fn paths(options: &Options) -> Result<Paths> {
   let local = match &options.local {
      Some(dir) => dir.clone(),
      None => env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unset")?.into(),
   };
   let install = plan::find(&local, options.discord.as_deref())?;
   let home = install.data.join("sunbird");
   Ok(Paths { high: local.join("high"), local, install, home })
}

/// high keeps its choices in memory while it runs and would write over ours.
fn require_closed(high: &Path) -> Result<()> {
   let dll = high.join("phoenix.dll");
   if dll.is_file() && fs::OpenOptions::new().write(true).open(&dll).is_err() {
      return Err("Discord is running with high. Quit Discord from the tray, then try again.".into());
   }
   Ok(())
}

fn install(options: &Options) -> Result<()> {
   let (plugins, native) = unpack()?;
   let Paths { local, high, install, home } = paths(options)?;
   println!("high {VERSION}, for Discord {} in {}", install.version, install.dir.display());
   require_closed(&high)?;

   let pins = serde_json::from_str(PINS).map_err(|err| format!("discord.json: {err}"))?;
   let starts = plan::starts(&local, &install, &pins, options.discord.is_some());
   if starts != install.root {
      println!("Discord updated itself to a build high does not know yet, so high keeps using its own copy");
   } else if !plan::tested(&pins, &install.version) {
      println!("note: high isn't tested with this Discord version, so some plugins may not work");
   }
   let dir = home.join("plugins");
   let libraries = home.join("native");
   for dir in [&dir, &libraries] {
      fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
   }
   let now: BTreeSet<String> = PLUGINS.iter().map(|&(name, _)| name.to_owned()).collect();

   // Before the plugins, so that none of them can start by itself.
   let fresh: BTreeSet<String> =
      now.iter().filter(|name| !dir.join(format!("{name}.wasm")).exists()).cloned().collect();
   let choices = home.join("plugins.json");
   let saved = read_optional(&choices)?;
   replace(&choices, plan::turn_off(saved.as_deref(), &fresh)?.as_bytes())?;
   // Whatever an earlier version placed and this one no longer has goes. A
   // plugin the user added is in no record, so it stays.
   let before = placed(&home)?;
   let mut left = now.clone();
   let mut removed = 0;
   for name in before.difference(&now) {
      match fs::remove_file(dir.join(format!("{name}.wasm"))) {
         Ok(()) => removed += 1,
         Err(err) if err.kind() == std::io::ErrorKind::NotFound => {},
         Err(err) => {
            println!("note: {name} could not be removed: {err}");
            left.insert(name.clone());
         },
      }
   }
   replace(&home.join(RECORD), plan::record(&left).as_bytes())?;
   let _ = fs::remove_file(home.join(OLD_RECORD));
   for (_, bytes) in &native {
      replace(&libraries.join(library(bytes)), bytes)?;
   }
   for (name, bytes) in &plugins {
      replace(&dir.join(format!("{name}.wasm")), bytes)?;
   }
   println!("{} plugins in {}: {} new, {removed} old ones removed", now.len(), dir.display(), fresh.len());
   if options.files_only {
      return Ok(());
   }

   let launcher = env::temp_dir().join(format!("high-setup-{}", std::process::id()));
   fs::create_dir_all(&launcher).map_err(|err| err.to_string())?;
   let exe = launcher.join("high.exe");
   replace(&exe, HIGH)?;
   println!("Starting Discord with high. Allow it to restart Discord if it asks.");
   let status = Command::new(&exe)
      .arg("--discord")
      .arg(&starts)
      .status()
      .map_err(|err| format!("the launcher did not start: {err}"))?;
   let _ = fs::remove_dir_all(&launcher);
   if !status.success() {
      return Err(format!("the launcher ended with {status}"));
   }
   println!("Done. Your plugins are in Discord under Settings > high.");
   Ok(())
}

fn uninstall(options: &Options) -> Result<()> {
   let (_, native) = unpack()?;
   let Paths { high, install, home, .. } = paths(options)?;
   require_closed(&high)?;
   let mut removed = 0;
   for name in placed(&home)? {
      removed += usize::from(fs::remove_file(home.join("plugins").join(format!("{name}.wasm"))).is_ok());
   }
   for (_, bytes) in &native {
      let _ = fs::remove_file(home.join("native").join(library(bytes)));
   }
   // The last is where high.exe notes the plugins it placed itself.
   for record in [RECORD, OLD_RECORD, "high-plugins.txt"] {
      let _ = fs::remove_file(home.join(record));
   }
   println!("{removed} plugins removed");
   let exe = high.join("high.exe");
   if !options.files_only && exe.is_file() {
      // A program can't delete its own folder, so a copy does it.
      let copy = env::temp_dir().join(format!("high-uninstall-{}.exe", std::process::id()));
      fs::copy(&exe, &copy).map_err(|err| err.to_string())?;
      let status = Command::new(&copy).arg("--discord").arg(&install.root).arg("--uninstall").status();
      let _ = fs::remove_file(&copy);
      status.map_err(|err| format!("high's uninstaller did not start: {err}"))?;
   }
   Ok(())
}

/// Every plugin an earlier run put there.
fn placed(home: &Path) -> Result<BTreeSet<String>> {
   let mut names = BTreeSet::new();
   for record in [RECORD, OLD_RECORD] {
      let text = read_optional(&home.join(record))?.unwrap_or_default();
      names.extend(text.lines().filter(|name| plan::plain(name)).map(str::to_owned));
   }
   Ok(names)
}

/// The name high looks for a library under.
fn library(bytes: &[u8]) -> String {
   let hash: String = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
   format!("{hash}.dll")
}

fn read_optional(path: &Path) -> Result<Option<String>> {
   match fs::read_to_string(path) {
      Ok(text) => Ok(Some(text)),
      Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
      Err(err) => Err(format!("{}: {err}", path.display())),
   }
}

/// Writes beside `path` first, so a stopped run never leaves half a file.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
   let mut fresh = path.as_os_str().to_owned();
   fresh.push(".new");
   fs::write(&fresh, bytes)
      .and_then(|()| fs::rename(&fresh, path))
      .map_err(|err| format!("{}: {err}", path.display()))
}
