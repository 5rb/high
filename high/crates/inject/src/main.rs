//! `high.exe`, the Windows launcher, also `phoenix-inject [phoenix.dll] [--
//! discord args]`.
//!
//! `Discord.exe` resolves its imports from System32 only (`DependentLoadFlags`
//! 0x800), so a DLL planted beside it is never loaded. This starts it
//! suspended and queues `LoadLibraryW(phoenix.dll)` as an APC on its main
//! thread, which runs once the OS loader finishes and before Discord's own
//! code. Quit Discord first: a second instance hands off to the running one
//! and exits.
//!
//! Without a DLL argument it installs itself to `%LOCALAPPDATA%\high` with
//! Start Menu and Desktop shortcuts, and puts the `phoenix.dll` and plugins it
//! carries in place before each launch. Once installed it offers a newer high
//! from GitHub, see `update.rs`. Discord's own files stay untouched, so its
//! updates never undo high. `--uninstall` removes both.
//!
//! `--channel <stable|prerelease>`, or `SUNBIRD_CHANNEL`, saves the update
//! channel in `launcher.conf` before the download, so an install whose
//! prerelease won't start can go back to stable without Sunbird's settings.
//!
//! `--discord <dir>`, or `SUNBIRD_DISCORD`, starts the Discord Phoenix in
//! `dir` (an install folder holding `app`, or the folder holding the
//! executable). Installing saves it in `discord.txt`, which later starts
//! follow. Without one saved, the launcher looks for Phoenix installs under
//! `%LOCALAPPDATA%` and asks which to use when it finds several.
//!
//! When it finds none, it offers to install Discord Phoenix into
//! `%LOCALAPPDATA%\DiscordPhoenix\app`, the official installer's folder: the
//! build the channel's `discord.json` pins, or the newest on one of Discord's
//! channels. `--install-discord` offers the same and replaces the Discord
//! there, keeping its data, then exits without starting it.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)] mod channel;
#[cfg(windows)] mod discord;
#[cfg(windows)] mod distro;
#[cfg(windows)] mod http;
#[cfg(windows)] mod install;
#[cfg(any(windows, test))] mod loaders;
#[cfg(windows)] mod plugins;
#[cfg(windows)] mod shortcuts;
#[cfg(windows)] mod update;
#[cfg(any(windows, test))] mod version_info;

#[cfg(windows)]
fn main() {
   misstep::install_panic_hook();
   if let Err(err) = windows::run() {
      windows::alert(&windows::describe(&err));
      std::process::exit(1);
   }
}

#[cfg(not(windows))]
fn main() {
   eprintln!("phoenix-inject only runs on Windows");
}

#[cfg(windows)]
mod windows {
   use std::{
      env,
      ffi::{
         OsStr,
         OsString,
         c_void,
      },
      fs,
      io::{
         self,
         Read as _,
      },
      os::windows::ffi::{
         OsStrExt,
         OsStringExt,
      },
      path::{
         Path,
         PathBuf,
      },
      process::Command,
      ptr,
      sync::atomic::{
         AtomicBool,
         Ordering,
      },
      thread,
      time::Duration,
   };

   use misstep::{
      OptionExt,
      ResultExt,
   };
   use sha2::{
      Digest as _,
      Sha256,
   };

   type Handle = *mut c_void;

   #[repr(C)]
   struct ProcessInformation {
      process:    Handle,
      thread:     Handle,
      process_id: u32,
      thread_id:  u32,
   }

   /// The loader this launcher installs, `HIGH_LOADER` when it was built,
   /// packed by `build.rs`.
   const LOADER: &[u8] = {
      let _ = env!("HIGH_LOADER");
      include_bytes!(concat!(env!("OUT_DIR"), "/loader.xz"))
   };
   /// The SHA-256 of the loader unpacked.
   const LOADER_SHA256: &[u8; 32] = include_bytes!(concat!(env!("OUT_DIR"), "/loader.sha256"));

   fn is_loader(bytes: &[u8]) -> bool {
      Sha256::digest(bytes).as_slice() == LOADER_SHA256
   }

   fn unpack_loader() -> io::Result<Vec<u8>> {
      let mut loader = Vec::new();
      lzma_rust2::XzReader::new(LOADER, false).read_to_end(&mut loader)?;
      if is_loader(&loader) {
         Ok(loader)
      } else {
         Err(io::Error::new(io::ErrorKind::InvalidData, "the loader inside high.exe is damaged"))
      }
   }
   /// The loader's version, as `crates/runtime/build.rs` bakes it.
   const VERSION: &str = env!("HIGH_VERSION");
   /// The Discord builds the loader is tested with.
   const PINS: &str = include_str!("../../../web/discord.json");
   /// This loader's key in `version.json`'s `discord_loaders`.
   const PLATFORM: &str = if cfg!(target_arch = "aarch64") {
      "windows-aarch64"
   } else {
      "windows-x86_64"
   };

   const CREATE_SUSPENDED: u32 = 0x4;
   const MEM_COMMIT_RESERVE: u32 = 0x3000;
   const PAGE_READWRITE: u32 = 0x4;

   #[link(name = "kernel32")]
   unsafe extern "system" {
      fn CreateProcessW(
         application: *const u16,
         command_line: *mut u16,
         process_attributes: *const c_void,
         thread_attributes: *const c_void,
         inherit_handles: i32,
         flags: u32,
         environment: *const c_void,
         directory: *const u16,
         startup: *const c_void,
         info: *mut ProcessInformation,
      ) -> i32;
      fn VirtualAllocEx(
         process: Handle,
         address: *const c_void,
         size: usize,
         kind: u32,
         protect: u32,
      ) -> *mut c_void;
      fn WriteProcessMemory(
         process: Handle,
         address: *mut c_void,
         buffer: *const c_void,
         size: usize,
         written: *mut usize,
      ) -> i32;
      fn GetModuleHandleW(name: *const u16) -> Handle;
      fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
      fn LoadLibraryW(name: *const u16) -> Handle;
      fn QueueUserAPC(function: *mut c_void, thread: Handle, data: usize) -> u32;
      fn ResumeThread(thread: Handle) -> u32;
      fn TerminateProcess(process: Handle, code: u32) -> i32;
      fn CloseHandle(handle: Handle) -> i32;
      fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
      fn Process32FirstW(snapshot: Handle, entry: *mut c_void) -> i32;
      fn Process32NextW(snapshot: Handle, entry: *mut c_void) -> i32;
      fn Module32FirstW(snapshot: Handle, entry: *mut c_void) -> i32;
      fn Module32NextW(snapshot: Handle, entry: *mut c_void) -> i32;
      fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> Handle;
      fn QueryFullProcessImageNameW(
         process: Handle,
         flags: u32,
         name: *mut u16,
         size: *mut u32,
      ) -> i32;
      fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
   }

   #[link(name = "advapi32")]
   unsafe extern "system" {
      fn RegDeleteKeyValueW(key: isize, sub_key: *const u16, value: *const u16) -> i32;
   }

   #[link(name = "user32")]
   unsafe extern "system" {
      fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
      fn MessageBoxW(window: Handle, text: *const u16, caption: *const u16, kind: u32) -> i32;
      fn SendMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
   }

   pub fn alert(text: &str) {
      message(text, 0x10);
   }

   fn inform(text: &str) {
      message(text, 0x40);
   }

   fn ask(text: &str) -> bool {
      // MB_YESNO | MB_ICONQUESTION, IDYES.
      message(text, 0x24) == 6
   }

   fn message(text: &str, kind: u32) -> i32 {
      let title = wide("high");
      if let Some(show) = task_dialog() {
         let (headline, detail) = text.split_once("\n\n").unwrap_or((text, ""));
         let (headline, detail) = (wide(headline), wide(detail));
         let config = TaskConfig {
            // TDCBF_YES_BUTTON | TDCBF_NO_BUTTON, or TDCBF_OK_BUTTON.
            common_buttons: if kind == 0x24 { 6 } else { 1 },
            ..task_config(&title, &headline, &detail)
         };
         let mut chosen = 0;
         // SAFETY: the config and its strings outlive this synchronous dialog.
         let result =
            unsafe { show(&raw const config, &raw mut chosen, ptr::null_mut(), ptr::null_mut()) };
         if result >= 0 {
            return chosen;
         }
      }
      // SAFETY: both strings are NUL-terminated and outlive the call.
      unsafe { MessageBoxW(ptr::null_mut(), wide(text).as_ptr(), title.as_ptr(), kind) }
   }

   /// `err` for a person: its outermost context, a sentence saying what
   /// happened and what to do, then the rest as details for a bug report.
   pub fn describe(err: &misstep::Report) -> String {
      let mut contexts = err.contexts().iter().rev();
      let Some(headline) = contexts.next() else {
         return err.to_string();
      };
      let details = contexts
         .map(ToString::to_string)
         .chain(err.chain().map(ToString::to_string))
         .collect::<Vec<_>>()
         .join(": ");
      format!("{headline}\n\nDetails: {details}")
   }

   const SNAPSHOT_PROCESSES: u32 = 0x2;
   const SNAPSHOT_MODULES: u32 = 0x8 | 0x10;
   /// `TERMINATE | QUERY_LIMITED_INFORMATION | SYNCHRONIZE`.
   const PROCESS_ACCESS: u32 = 0x0010_1001;

   /// The UTF-16 text in `entry` from byte `at`, up to its NUL.
   fn entry_text(entry: &[u8], at: usize) -> OsString {
      let units: Vec<u16> = entry[at..]
         .as_chunks::<2>()
         .0
         .iter()
         .map(|pair| u16::from_le_bytes(*pair))
         .take_while(|&unit| unit != 0)
         .collect();
      OsString::from_wide(&units)
   }

   /// Every running process of `exe`, opened to end it: Discord's main
   /// process and its helpers. In a channel install that includes an older
   /// build still running, which a second start would hand off to. When
   /// replacing an install, include its helpers but stay inside that folder.
   fn running(exe: &Path, replacing: bool) -> Vec<(Handle, u32)> {
      let name = exe.file_name().unwrap_or_default();
      let want = exe.as_os_str().to_string_lossy().to_lowercase();
      let channel = |exe: &Path| {
         let root = crate::channel::root(exe.parent()?)?;
         Some(root.as_os_str().to_string_lossy().to_lowercase())
      };
      let want_channel = channel(exe);
      // SAFETY: a process snapshot of the whole system.
      let snapshot = unsafe { CreateToolhelp32Snapshot(SNAPSHOT_PROCESSES, 0) };
      if snapshot as isize == -1 {
         return Vec::new();
      }
      // `PROCESSENTRY32W`: its size first, the pid at 8, the file name at 44.
      let mut entry = [0u64; 71];
      entry[0] = 568;
      let mut found = Vec::new();
      // SAFETY: `entry` is a 568-byte `PROCESSENTRY32W` with its size set.
      let mut more = unsafe { Process32FirstW(snapshot, entry.as_mut_ptr().cast()) } != 0;
      while more {
         let bytes: &[u8] = as_bytes(&entry);
         let pid = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
         let image = entry_text(bytes, 44);
         if image.eq_ignore_ascii_case(name) || replacing && discord_helper(&image) {
            // SAFETY: opens by pid, checked for null below.
            let process = unsafe { OpenProcess(PROCESS_ACCESS, 0, pid) };
            if !process.is_null() {
               let mut path = [0u16; 1024];
               let mut len = u32::try_from(path.len()).unwrap_or(1024);
               // SAFETY: `path` holds `len` units.
               let named = unsafe {
                  QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &raw mut len)
               } != 0;
               let path = String::from_utf16_lossy(&path[..len as usize]).to_lowercase();
               let same = if replacing {
                  Path::new(&path).parent() == Path::new(&want).parent()
               } else {
                  path == want || want_channel.is_some() && channel(Path::new(&path)) == want_channel
               };
               if named && same {
                  found.push((process, pid));
               } else {
                  // SAFETY: opened above, closed once.
                  unsafe { CloseHandle(process) };
               }
            }
         }
         // SAFETY: as above.
         more = unsafe { Process32NextW(snapshot, entry.as_mut_ptr().cast()) } != 0;
      }
      // SAFETY: the snapshot is closed once.
      unsafe { CloseHandle(snapshot) };
      found
   }

   fn discord_helper(image: &OsStr) -> bool {
      let name = image.to_string_lossy().to_ascii_lowercase();
      matches!(
         name.as_str(),
         "discord_media.exe"
            | "discordhookhelper.exe"
            | "discordhookhelper64.exe"
            | "discordsystemhelper.exe"
            | "discord phoenix crash handler.exe"
            | "video-codec-probe.exe"
      ) || name.starts_with("discord") && name.ends_with(" helper (crash handler).exe")
   }

   fn finish_processes(open: Vec<(Handle, u32)>, terminate: bool) -> misstep::Result<()> {
      if terminate {
         for &(process, _) in &open {
            // SAFETY: opened with TERMINATE by `running`.
            unsafe { TerminateProcess(process, 0) };
         }
      }
      let mut stopped = true;
      for (process, _) in open {
         if terminate {
            // SAFETY: opened with SYNCHRONIZE by `running`.
            stopped &= unsafe { WaitForSingleObject(process, 5000) } == 0;
         }
         // SAFETY: opened by `running`, closed once.
         unsafe { CloseHandle(process) };
      }
      if !stopped {
         misstep::bail!("high couldn't close Discord. Quit Discord and try again.");
      }
      Ok(())
   }

   /// Whether process `pid` has a module named `dll` loaded.
   fn has_module(pid: u32, dll: &OsStr) -> bool {
      // SAFETY: a module snapshot of one process.
      let snapshot = unsafe { CreateToolhelp32Snapshot(SNAPSHOT_MODULES, pid) };
      if snapshot as isize == -1 {
         return false;
      }
      // `MODULEENTRY32W`: its size first, the module name at 48.
      let mut entry = [0u64; 135];
      entry[0] = 1080;
      let mut found = false;
      // SAFETY: `entry` is a 1080-byte `MODULEENTRY32W` with its size set.
      let mut more = unsafe { Module32FirstW(snapshot, entry.as_mut_ptr().cast()) } != 0;
      while more && !found {
         found = entry_text(as_bytes(&entry), 48).eq_ignore_ascii_case(dll);
         // SAFETY: as above.
         more = unsafe { Module32NextW(snapshot, entry.as_mut_ptr().cast()) } != 0;
      }
      // SAFETY: the snapshot is closed once.
      unsafe { CloseHandle(snapshot) };
      found
   }

   const fn as_bytes(words: &[u64]) -> &[u8] {
      // SAFETY: any `u64`s are valid bytes, and the length covers them.
      unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words)) }
   }

   fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
      text.as_ref().encode_wide().chain([0]).collect()
   }

   fn append_quoted(command: &mut Vec<u16>, arg: &OsStr) {
      const QUOTE: u16 = b'"' as u16;
      const SLASH: u16 = b'\\' as u16;
      command.push(QUOTE);
      let mut slashes = 0;
      for unit in arg.encode_wide() {
         if unit == SLASH {
            slashes += 1;
            continue;
         }
         // Windows treats backslashes before a quote as escapes.
         let count = if unit == QUOTE {
            slashes * 2 + 1
         } else {
            slashes
         };
         command.extend(std::iter::repeat_n(SLASH, count));
         command.push(unit);
         slashes = 0;
      }
      command.extend(std::iter::repeat_n(SLASH, slashes * 2));
      command.push(QUOTE);
   }

   fn check(ok: bool) -> io::Result<()> {
      if ok {
         Ok(())
      } else {
         Err(io::Error::last_os_error())
      }
   }

   /// `--wait-pid <pid>`, which an in-app restart passes so this starts
   /// Discord only once the old one is gone.
   fn wait_pid(
      args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
   ) -> misstep::Result<Option<u32>> {
      if args.next_if(|arg| arg == "--wait-pid").is_none() {
         return Ok(None);
      }
      let pid = args
         .next()
         .and_then(|pid| pid.to_str()?.parse::<u32>().ok())
         .context("--wait-pid needs a process id")?;
      Ok(Some(pid))
   }

   /// Waits up to `timeout` for process `pid` to exit. One already gone, or
   /// one this can't open, doesn't wait.
   fn wait_for_exit(pid: u32, timeout: Duration) {
      const SYNCHRONIZE: u32 = 0x0010_0000;
      // SAFETY: opens by pid, checked for null below.
      let process = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
      if process.is_null() {
         return;
      }
      let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
      // SAFETY: opened with SYNCHRONIZE above, and closed once.
      unsafe {
         WaitForSingleObject(process, millis);
         CloseHandle(process);
      }
   }

   /// Picks the update channel like `--channel`.
   const CHANNEL_VAR: &str = "SUNBIRD_CHANNEL";
   /// Picks the Discord install like `--discord`. Discord inherits it, so
   /// every restart through the launcher starts the same install.
   const DISCORD_VAR: &str = "SUNBIRD_DISCORD";

   /// Where the launcher takes Sunbird from, as `crates/runtime/src/update.rs`
   /// names them in `launcher.conf`.
   #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
   enum Channel {
      #[default]
      Stable,
      Prerelease,
   }

   impl Channel {
      fn parse(name: &str) -> Option<Self> {
         match name.trim() {
            "stable" => Some(Self::Stable),
            "prerelease" => Some(Self::Prerelease),
            _ => None,
         }
      }

      const fn name(self) -> &'static str {
         match self {
            Self::Stable => "stable",
            Self::Prerelease => "prerelease",
         }
      }

      /// Where `site` serves this channel's `version.json` and `plugins/`.
      fn base(self, site: &str) -> String {
         match self {
            Self::Stable => site.to_owned(),
            Self::Prerelease => format!("{site}/prerelease"),
         }
      }

      /// The channel loader `version` was published on: prerelease builds
      /// carry `-pre.<run>`.
      fn of_version(version: &str) -> Self {
         if version.contains("-pre.") {
            Self::Prerelease
         } else {
            Self::Stable
         }
      }

      /// The last `channel=` line of `conf`; a missing or unknown one is
      /// stable.
      fn from_conf(conf: &str) -> Self {
         conf
            .lines()
            .rev()
            .find_map(|line| {
               let (key, value) = line.split_once('=')?;
               (key.trim() == "channel").then_some(value)
            })
            .and_then(Self::parse)
            .unwrap_or_default()
      }
   }

   /// `--channel <name>`, which comes before the other arguments.
   fn channel_arg(
      args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
   ) -> misstep::Result<Option<Channel>> {
      if args.next_if(|arg| arg == "--channel").is_none() {
         return Ok(None);
      }
      let name = args
         .next()
         .context("--channel needs stable or prerelease")?;
      named_channel(&name.to_string_lossy()).map(Some)
   }

   /// `--discord <dir>`, which comes after `--channel`.
   fn discord_arg(
      args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
   ) -> misstep::Result<Option<PathBuf>> {
      if args.next_if(|arg| arg == "--discord").is_none() {
         return Ok(None);
      }
      let dir = args
         .next()
         .filter(|dir| !dir.is_empty())
         .context("--discord needs the folder Discord Phoenix is installed in")?;
      Ok(Some(PathBuf::from(dir)))
   }

   /// Whether `args` hand the launcher a DLL: a dev run, which installs
   /// nothing, so it starts the saved Discord like the installed launcher.
   fn dev_run(args: &[OsString]) -> bool {
      args
         .iter()
         .take_while(|arg| *arg != "--")
         .any(|arg| is_dll(arg))
   }

   fn is_dll(arg: &OsStr) -> bool {
      Path::new(arg)
         .extension()
         .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
   }

   /// Where the launcher saves the Discord install it starts.
   const DISCORD_FILE: &str = "discord.txt";

   /// The official installer's Discord, when nothing else names one.
   fn default_app(local: &Path) -> PathBuf {
      local.join(r"DiscordPhoenix\app")
   }

   /// The saved Discord install, while it still holds Phoenix.
   fn saved_app(home: &Path) -> Option<PathBuf> {
      let saved = PathBuf::from(fs::read_to_string(home.join(DISCORD_FILE)).ok()?.trim());
      if let Some(app) = crate::discord::app_in(&saved) {
         return Some(app);
      }
      // A saved channel install whose builds can't be listed (Windows lets
      // known files open without list access) stays picked, rather than
      // discovering and launching a different install. Any other saved path
      // without Phoenix falls through to discovery.
      saved.join("Update.exe").is_file().then_some(saved)
   }

   fn save_app(home: &Path, app: &Path) {
      let saved = crate::discord::saved_path(app);
      let _ = fs::create_dir_all(home)
         .and_then(|()| fs::write(home.join(DISCORD_FILE), saved.as_os_str().as_encoded_bytes()));
   }

   /// The folder holding Discord's executable: `--discord`'s, saved when this
   /// run installs Sunbird, else `SUNBIRD_DISCORD`'s, else the saved one
   /// unless this run installs, else the only Phoenix install found or the
   /// one the user picks, which is saved. With none found, the one the user
   /// installs from the `wanted` channel's pins. `None` when the user closed a
   /// picker.
   fn discord_app(
      local: &Path,
      home: &Path,
      asked: Option<PathBuf>,
      installing: bool,
      wanted: Option<Channel>,
   ) -> misstep::Result<Option<PathBuf>> {
      let var = env::var_os(DISCORD_VAR)
         .filter(|dir| !dir.is_empty())
         .map(PathBuf::from);
      let mut pins = None;
      let (mut app, mut save) = if let Some(dir) = asked {
         (crate::discord::app_in(&dir).unwrap_or(dir), installing)
      } else if let Some(dir) = var {
         (crate::discord::app_in(&dir).unwrap_or(dir), false)
      } else if let Some(app) = saved_app(home).filter(|_| !installing) {
         (app, false)
      } else {
         let mut found = crate::discord::installs(local);
         let picked = match found.len() {
            0 => {
               let app = default_app(local);
               // Never over a Discord already there.
               let missing = crate::discord::client(&app).is_none();
               if missing && install_discord(local, home, channel(local, &app, wanted)?)?.is_none()
               {
                  return Ok(None);
               }
               return Ok(Some(app));
            },
            1 => 0,
            _ => {
               pins = discord_pins(wanted.unwrap_or_default());
               let supported = pins
                  .as_deref()
                  .and_then(|pins| crate::loaders::pinned(pins, PLATFORM));
               let Some(picked) = pick(&found, &default_app(local), supported) else {
                  return Ok(None);
               };
               picked
            },
         };
         (found.swap_remove(picked), true)
      };
      if installing
         && crate::discord::phoenix(&app).is_some()
         && let Some(build) = crate::discord::effective(home, &app)
      {
         let selected = wanted.unwrap_or(channel(local, &app, None)?);
         if selected != wanted.unwrap_or_default() || pins.is_none() {
            pins = discord_pins(selected);
         }
         if let Some(pins) = pins
            && crate::loaders::unsupported(&pins, PLATFORM, &build)
            && let Some(pin) = crate::loaders::pin(&pins, PLATFORM).filter(crate::install::usable)
         {
            let target = default_app(local);
            let current = crate::discord::phoenix(&target);
            let reuse = current.is_some()
               && crate::discord::effective(home, &target).as_ref() == Some(&pin.version);
            let action = if reuse { "Use" } else { "Install" };
            let detail = if reuse || !target.exists() {
               target.display().to_string()
            } else {
               format!(
                  "Close Discord and replace the app in {}. Any call will end.",
                  target.display()
               )
            };
            match offer_pin(&build, &pin.version, action, &detail) {
               Choice::Picked(0) => {
                  if !reuse && !place_discord(home, &target, &pin, current.as_deref())? {
                     return Ok(None);
                  }
                  channel(local, &target, Some(selected))?;
                  app = target;
                  save = true;
               },
               Choice::Picked(_) => {},
               _ => return Ok(None),
            }
         }
      }
      if save && crate::discord::phoenix(&app).is_some() {
         save_app(home, &app);
      }
      // The channel install rather than its build, so a restart after
      // Discord's updater added a build starts the newest.
      // SAFETY: the launcher is single-threaded.
      unsafe { env::set_var(DISCORD_VAR, crate::discord::saved_path(&app)) };
      Ok(Some(app))
   }

   fn discord_pins(channel: Channel) -> Option<String> {
      let _ = channel;
      Some(PINS.to_owned())
   }

   fn offer_pin(build: &str, pin: &str, action: &str, detail: &str) -> Choice {
      let warning = format!("high doesn't support Discord {build}.");
      let install = format!("{action} Discord {pin} (recommended)");
      let content = "Discord may crash or some plugins may not work.";
      match command_links(&warning, content, &[
         format!("{install}\n{detail}"),
         format!("Continue with Discord {build} anyway"),
      ]) {
         Choice::NoDialog if ask(&format!("{warning}\n{content}\n\n{install}?\n{detail}")) => {
            Choice::Picked(0)
         },
         choice => choice,
      }
   }

   /// `TASKDIALOG_BUTTON`, which `commctrl.h` packs to 1 byte.
   #[repr(C, packed)]
   struct TaskButton {
      id:   i32,
      text: *const u16,
   }

   /// `TASKDIALOGCONFIG`, packed like its button.
   #[repr(C, packed)]
   struct TaskConfig {
      size:              u32,
      parent:            Handle,
      instance:          Handle,
      flags:             i32,
      common_buttons:    i32,
      title:             *const u16,
      icon:              *const u16,
      instruction:       *const u16,
      content:           *const u16,
      button_count:      u32,
      buttons:           *const TaskButton,
      default_button:    i32,
      radio_count:       u32,
      radios:            *const TaskButton,
      default_radio:     i32,
      verification:      *const u16,
      expanded:          *const u16,
      expanded_control:  *const u16,
      collapsed_control: *const u16,
      footer_icon:       *const u16,
      footer:            *const u16,
      callback:          Option<TaskCallback>,
      callback_data:     isize,
      width:             u32,
   }

   type TaskDialog =
      unsafe extern "system" fn(*const TaskConfig, *mut i32, *mut i32, *mut i32) -> i32;
   type TaskCallback = unsafe extern "system" fn(Handle, u32, usize, isize, isize) -> i32;

   /// Common Controls 6's `TaskDialogIndirect`, which the launcher's manifest
   /// asks for.
   fn task_dialog() -> Option<TaskDialog> {
      // SAFETY: a NUL-terminated name.
      let comctl = unsafe { LoadLibraryW(wide("comctl32.dll").as_ptr()) };
      if comctl.is_null() {
         return None;
      }
      // SAFETY: a loaded module and a NUL-terminated name.
      let show = unsafe { GetProcAddress(comctl, c"TaskDialogIndirect".as_ptr().cast()) };
      // SAFETY: `TaskDialogIndirect`'s signature in `commctrl.h`.
      (!show.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, TaskDialog>(show) })
   }

   // MAKEINTRESOURCE(1), the launcher's icon group in winres.rs.
   const SUNBIRD_ICON: *const u16 = ptr::without_provenance(1);

   /// A task dialog showing `title`, `instruction` and `content`, which must
   /// outlive it, with the launcher's icon.
   fn task_config(title: &[u16], instruction: &[u16], content: &[u16]) -> TaskConfig {
      TaskConfig {
         size:              size_of::<TaskConfig>().try_into().unwrap_or(u32::MAX),
         parent:            ptr::null_mut(),
         // SAFETY: null names the current executable.
         instance:          unsafe { GetModuleHandleW(ptr::null()) },
         flags:             0,
         common_buttons:    0,
         title:             title.as_ptr(),
         icon:              SUNBIRD_ICON,
         instruction:       instruction.as_ptr(),
         content:           content.as_ptr(),
         button_count:      0,
         buttons:           ptr::null(),
         default_button:    0,
         radio_count:       0,
         radios:            ptr::null(),
         default_radio:     0,
         verification:      ptr::null(),
         expanded:          ptr::null(),
         expanded_control:  ptr::null(),
         collapsed_control: ptr::null(),
         footer_icon:       ptr::null(),
         footer:            ptr::null(),
         callback:          Some(on_dialog),
         callback_data:     0,
         width:             0,
      }
   }

   /// Asks which of several Discord installs to start, by index. `None` when
   /// the user cancels. Without the task dialog it takes `default`, the
   /// official installer's, when found, else the first, and says so. The
   /// install of `supported`, the channel's pinned build, is marked.
   fn pick(apps: &[PathBuf], default: &Path, supported: Option<&str>) -> Option<usize> {
      let labels: Vec<String> = apps
         .iter()
         .map(|app| {
            let version = crate::discord::phoenix(app)
               .and_then(|exe| crate::discord::version(&exe))
               .unwrap_or_else(|| "of an unknown version".to_owned());
            let note = if supported == Some(version.as_str()) {
               " (supported)"
            } else {
               ""
            };
            format!("Discord {version}{note}\n{}", app.display())
         })
         .collect();
      let picked = command_links(
         "Which Discord should high start?",
         "high found more than one Discord Phoenix install and starts the one you pick from \
          now on. Run the high installer again to switch.",
         &labels,
      );
      match picked {
         Choice::Picked(index) => Some(index),
         Choice::Declined => None,
         Choice::NoDialog => {
            let index = apps.iter().position(|app| app == default).unwrap_or(0);
            inform(&format!(
               "high found {} Discord Phoenix installs and starts the one in {}.\n\nRun the \
                high installer with --discord <folder> to start another.",
               apps.len(),
               apps[index].display()
            ));
            Some(index)
         },
      }
   }

   /// What the user did with the picker.
   enum Choice {
      Picked(usize),
      Declined,
      NoDialog,
   }

   /// A task dialog with one command link per label, the first the default,
   /// and Cancel.
   fn command_links(instruction: &str, content: &str, labels: &[String]) -> Choice {
      /// The first button's id; Cancel is 2.
      const FIRST: i32 = 100;
      let Some(show) = task_dialog() else {
         return Choice::NoDialog;
      };
      let texts: Vec<Vec<u16>> = labels.iter().map(wide).collect();
      let buttons: Vec<TaskButton> = texts
         .iter()
         .zip(FIRST..)
         .map(|(text, id)| TaskButton { id, text: text.as_ptr() })
         .collect();
      let (title, instruction, content) = (wide("high"), wide(instruction), wide(content));
      let config = TaskConfig {
         // `TDF_ALLOW_DIALOG_CANCELLATION | TDF_USE_COMMAND_LINKS`.
         flags: 0x18,
         // `TDCBF_CANCEL_BUTTON`.
         common_buttons: 0x8,
         button_count: buttons.len().try_into().unwrap_or(0),
         buttons: buttons.as_ptr(),
         default_button: FIRST,
         ..task_config(&title, &instruction, &content)
      };
      let mut chosen = 0;
      // SAFETY: the config's strings and buttons outlive the call, and the
      // outputs left null are optional.
      let result =
         unsafe { show(&raw const config, &raw mut chosen, ptr::null_mut(), ptr::null_mut()) };
      if result < 0 {
         return Choice::NoDialog;
      }
      usize::try_from(chosen - FIRST)
         .ok()
         .filter(|&index| index < labels.len())
         .map_or(Choice::Declined, Choice::Picked)
   }

   /// What the progress dialog's callback reads.
   struct Watch<'a> {
      progress: &'a crate::install::Progress,
      finished: &'a AtomicBool,
      /// Set when the callback closed the dialog because the work finished.
      closed:   AtomicBool,
   }

   /// Set once the user cancels a progress dialog, so nothing downloads again
   /// from another source after it.
   static CANCELED: AtomicBool = AtomicBool::new(false);

   /// Runs `work` on another thread under a task dialog with a progress bar
   /// and Cancel. `None` when the user canceled, which `work` sees in its
   /// `Progress`. Without the task dialog it waits for `work` unseen.
   fn progress<T: Send>(
      instruction: &str,
      opening: &str,
      work: impl FnOnce(&crate::install::Progress) -> misstep::Result<T> + Send,
   ) -> Option<misstep::Result<T>> {
      let state = crate::install::Progress::default();
      let finished = AtomicBool::new(false);
      thread::scope(|scope| {
         let worker = scope.spawn(|| {
            let result = work(&state);
            finished.store(true, Ordering::Release);
            result
         });
         let watch = Watch {
            progress: &state,
            finished: &finished,
            closed:   AtomicBool::new(false),
         };
         let canceled =
            show_progress(instruction, opening, &watch) && !watch.closed.load(Ordering::Acquire);
         if canceled {
            state.cancel.store(true, Ordering::Relaxed);
            CANCELED.store(true, Ordering::Relaxed);
         }
         let result = worker
            .join()
            .unwrap_or_else(|_| Err(misstep::report!("the install stopped unexpectedly")));
         (!canceled).then_some(result)
      })
   }

   /// Shows the progress dialog until the user cancels or `watch` finishes,
   /// false without the task dialog.
   fn show_progress(instruction: &str, opening: &str, watch: &Watch<'_>) -> bool {
      let Some(show) = task_dialog() else {
         return false;
      };
      let (title, instruction) = (wide("high"), wide(instruction));
      // As wide as the lines that replace it, which keep its size.
      let content = wide(opening);
      let config = TaskConfig {
         // `TDF_ALLOW_DIALOG_CANCELLATION | TDF_SHOW_PROGRESS_BAR |
         // TDF_CALLBACK_TIMER`.
         flags: 0xA08,
         // `TDCBF_CANCEL_BUTTON`.
         common_buttons: 0x8,
         callback_data: ptr::from_ref(watch) as isize,
         ..task_config(&title, &instruction, &content)
      };
      // SAFETY: the config's strings and `watch` outlive the call, which
      // returns once the dialog is closed, and the outputs left null are
      // optional.
      unsafe {
         show(
            &raw const config,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
         ) >= 0
      }
   }

   /// Sets the window icon and updates dialogs that have a progress bar.
   unsafe extern "system" fn on_dialog(
      window: Handle,
      note: u32,
      _: usize,
      _: isize,
      data: isize,
   ) -> i32 {
      const TDN_CREATED: u32 = 0;
      const TDN_TIMER: u32 = 4;
      const TDM_CLICK_BUTTON: u32 = 0x400 + 102;
      const TDM_SET_PROGRESS_BAR_RANGE: u32 = 0x400 + 105;
      const TDM_SET_PROGRESS_BAR_POS: u32 = 0x400 + 106;
      const TDM_UPDATE_ELEMENT_TEXT: u32 = 0x400 + 114;
      const IDCANCEL: usize = 2;
      if note == TDN_CREATED {
         // SAFETY: the shared icon belongs to this module for its lifetime.
         unsafe {
            let icon = LoadIconW(GetModuleHandleW(ptr::null()), SUNBIRD_ICON);
            SendMessageW(window, 0x80, 0, icon as isize); // WM_SETICON, ICON_SMALL
            SendMessageW(window, 0x80, 1, icon as isize); // ICON_BIG
         }
      }
      if data == 0 {
         return 0;
      }
      // SAFETY: `show_progress` passes a `Watch` that outlives the dialog.
      let watch = unsafe { &*(data as *const Watch<'_>) };
      match note {
         // SAFETY: the dialog's window, on its own thread. The range is
         // `MAKELPARAM(0, 1000)`.
         TDN_CREATED => unsafe {
            SendMessageW(window, TDM_SET_PROGRESS_BAR_RANGE, 0, 1000 << 16);
         },
         TDN_TIMER => {
            let progress = watch.progress;
            let text = progress
               .text
               .lock()
               .unwrap_or_else(std::sync::PoisonError::into_inner)
               .clone();
            let permille = progress.permille.load(Ordering::Relaxed) as usize;
            // SAFETY: the dialog's window, on its own thread, and a
            // NUL-terminated text that outlives the call.
            unsafe {
               SendMessageW(window, TDM_SET_PROGRESS_BAR_POS, permille, 0);
               if !text.is_empty() {
                  SendMessageW(
                     window,
                     TDM_UPDATE_ELEMENT_TEXT,
                     0,
                     wide(&text).as_ptr() as isize,
                  );
               }
            }
            if watch.finished.load(Ordering::Acquire) {
               watch.closed.store(true, Ordering::Release);
               // SAFETY: as above.
               unsafe { SendMessageW(window, TDM_CLICK_BUTTON, IDCANCEL, 0) };
            }
         },
         _ => {},
      }
      0
   }

   /// The channel `SUNBIRD_CHANNEL` asks for. It is removed, so Discord and
   /// the launcher an in-app restart starts don't inherit it.
   fn take_env() -> Option<String> {
      let channel = env::var(CHANNEL_VAR).ok().filter(|name| !name.is_empty());
      // SAFETY: the launcher is single-threaded.
      unsafe { env::remove_var(CHANNEL_VAR) };
      channel
   }

   /// The channel `--channel`, or else `var`, asks for, if any.
   fn asked_channel(
      args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
      var: Option<&str>,
   ) -> misstep::Result<Option<Channel>> {
      if let Some(channel) = channel_arg(args)? {
         return Ok(Some(channel));
      }
      var.map(named_channel).transpose()
   }

   fn named_channel(name: &str) -> misstep::Result<Channel> {
      Channel::parse(name).with_context(|| {
         format!("There is no high channel named {name:?}. Use stable or prerelease.")
      })
   }

   /// `launcher.conf` in Sunbird's home beside `app`'s data, which its
   /// settings write (`crates/runtime-desktop/src/config.rs`).
   fn conf_path(local: &Path, app: &Path) -> PathBuf {
      crate::discord::data_dir(local, app)
         .join("sunbird")
         .join("launcher.conf")
   }

   /// The channel to update from: the one asked for, saved first so
   /// Sunbird's settings and later starts follow it, or the saved one.
   fn channel(local: &Path, app: &Path, asked: Option<Channel>) -> misstep::Result<Channel> {
      let path = conf_path(local, app);
      let conf = match fs::read_to_string(&path) {
         Ok(conf) => conf,
         Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
         // Saving would drop the file's other settings unseen.
         Err(err) if asked.is_some() => {
            misstep::bail!("high couldn't read {}: {err}", path.display());
         },
         Err(_) => return Ok(Channel::default()),
      };
      let Some(asked) = asked else {
         return Ok(Channel::from_conf(&conf));
      };
      // Without a line it is stable, so going back needs no file.
      if Channel::from_conf(&conf) != asked {
         let fresh = path.with_extension("conf.launcher");
         fs::create_dir_all(path.parent().unwrap_or(local))
            .and_then(|()| fs::write(&fresh, with_channel(&conf, asked)))
            .and_then(|()| fs::rename(&fresh, &path))
            .with_context(|| format!("high couldn't save its channel in {}.", path.display()))?;
      }
      Ok(asked)
   }

   /// `conf` with its `channel=` lines replaced by one for `channel`.
   fn with_channel(conf: &str, channel: Channel) -> String {
      let mut text = String::new();
      for line in conf.lines() {
         if line
            .split_once('=')
            .is_none_or(|(key, _)| key.trim() != "channel")
         {
            text.push_str(line);
            text.push('\n');
         }
      }
      text.push_str("channel=");
      text.push_str(channel.name());
      text.push('\n');
      text
   }

   pub fn run() -> misstep::Result<()> {
      let local = env::var_os("LOCALAPPDATA")
         .filter(|dir| !dir.is_empty())
         .map(PathBuf::from)
         .context("Windows didn't say where your AppData folder is (LOCALAPPDATA is unset).")?;
      let home = local.join("high");
      let channel_var = take_env();
      let mut args = env::args_os().skip(1).peekable();
      if let Some(pid) = wait_pid(&mut args)? {
         wait_for_exit(pid, Duration::from_secs(15));
      }
      let asked = asked_channel(&mut args, channel_var.as_deref())?;
      let asked_app = discord_arg(&mut args)?;
      if args.peek().is_some_and(|arg| arg == "--uninstall") {
         uninstall(&local, &home, asked_app.as_deref());
         return Ok(());
      }
      if args.peek().is_some_and(|arg| arg == "--install-discord") {
         return reinstall_discord(&local, &home, asked);
      }
      let args: Vec<OsString> = args.collect();
      let installing =
         !dev_run(&args) && !same_file(&env::current_exe()?, &home.join("high.exe"));
      let mut args = args.into_iter().peekable();
      let Some(app) = discord_app(&local, &home, asked_app, installing, asked)? else {
         return Ok(());
      };
      let mut no_runtime = false;
      while args
         .next_if(|arg| arg == "--no-runtime" || arg == "--gate-only")
         .is_some()
      {
         no_runtime = true;
      }
      let exe = phoenix_exe(&app)?;
      let explicit = args.next_if(|arg| is_dll(arg));
      while args
         .next_if(|arg| arg == "--no-runtime" || arg == "--gate-only")
         .is_some()
      {
         no_runtime = true;
      }
      let launcher = if explicit.is_some() {
         env::current_exe()?
      } else {
         home.join("high.exe")
      };
      // Not while Discord runs, which would keep the high it has, nor before
      // this one is installed with its shortcuts.
      if !installing && explicit.is_none() && !no_runtime && running(&exe, false).is_empty() && updated(&home) {
         return Ok(());
      }
      let dll = if let Some(path) = &explicit {
         PathBuf::from(path)
      } else {
         install(&home, &app)?
      };
      let dll = dll
         .canonicalize()
         .context("high couldn't find its phoenix.dll. Run the high setup again.")?;
      args.next_if(|arg| arg == "--");
      let args: Vec<OsString> = args.collect();

      // A second Discord hands off to the running one and exits, so Sunbird
      // would never run in the Discord the user sees.
      let open = running(&exe, false);
      if !open.is_empty() {
         let dll_name = dll.file_name().unwrap_or_default();
         let with_sunbird = open.iter().any(|&(_, pid)| has_module(pid, dll_name));
         let restart = if no_runtime {
            ask(
               "Discord is already running.\n\nRestart it without the high plugin runtime? A \
                call you are in will end.",
            )
         } else {
            !with_sunbird
               && ask(
                  "Discord is already running without high.\n\nRestart it with high? A call \
                   you are in will end.",
               )
         };
         finish_processes(open, restart)?;
         if !restart {
            // Brings the running Discord forward, or leaves it as the user chose.
            if with_sunbird {
               Command::new(&exe).args(&args).current_dir(&app).spawn()?;
            }
            return Ok(());
         }
      }

      if let Err(err) = crate::discord::apply(&home, &app) {
         alert(&format!("{err:#}"));
      }
      if explicit.is_none() {
         // The home the loader reads. Discord starts without them all the same.
         let plugins = crate::discord::data_dir(&local, &app).join("sunbird");
         if let Err(err) = crate::plugins::place(&plugins) {
            alert(&format!("high couldn't put its plugins into {}: {err}", plugins.display()));
         }
      }
      // An update may have renamed the executable.
      let exe = crate::discord::client(&app).unwrap_or(exe);
      set_restart_env(&launcher, explicit.as_ref().map(|_| dll.as_path()), no_runtime);
      launch(&exe, &app, &dll, &args).context(
         "high couldn't start Discord. If an antivirus blocked it, allow high and open it \
          again.",
      )
   }

   /// Offers a newer high when there is one. True once that one is starting in
   /// place of this launcher. Any failure leaves this one to start Discord.
   fn updated(home: &Path) -> bool {
      crate::update::clean(home);
      let Some(update) = crate::update::find(home) else {
         return false;
      };
      let version = &update.version;
      if !ask(&format!(
         "high {version} is ready. Update now?\n\nYou have {}. Your settings stay as they are.\n\n\
          أكو نسخة جديدة من high. تحدّث هسه؟ إعداداتك تبقى مثل ما هي.",
         crate::update::RELEASE.unwrap_or_default()
      )) {
         crate::update::declined(home, &update);
         return false;
      }
      let fresh = match progress(
         &format!("Updating high to {version}"),
         "Downloading from GitHub...",
         |progress| crate::update::download(home, &update, progress),
      ) {
         // Canceled. The worker removed what it had.
         None => return false,
         Some(Ok(fresh)) => fresh,
         Some(Err(err)) => {
            alert(&describe(&err.context(
               "high couldn't download the update. Discord starts with the high you have.",
            )));
            return false;
         },
      };
      let args: Vec<OsString> = env::args_os().skip(1).collect();
      if let Err(err) = crate::update::switch(&home.join("high.exe"), &fresh, &args) {
         alert(&format!(
            "high couldn't start the update. Discord starts with the high you have.\n\nDetails: {err}"
         ));
         return false;
      }
      true
   }

   /// `--install-discord`: installs the build the user picks in place of the
   /// official installer's Discord, without starting it.
   fn reinstall_discord(local: &Path, home: &Path, asked: Option<Channel>) -> misstep::Result<()> {
      let app = default_app(local);
      if let Some(version) = install_discord(local, home, channel(local, &app, asked)?)? {
         inform(&format!(
            "Discord {version} is installed in {}.",
            app.display()
         ));
      }
      Ok(())
   }

   /// Installs the Discord Phoenix build the user picks into the official
   /// installer's folder, in place of any there, and saves it as the one to
   /// start. Discord's data beside it stays. The installed version, `None`
   /// when the user canceled.
   fn install_discord(
      local: &Path,
      home: &Path,
      _channel: Channel,
   ) -> misstep::Result<Option<String>> {
      let app = default_app(local);
      let current = crate::discord::phoenix(&app);
      let installed = current.as_deref().and_then(crate::discord::version);
      let builds = crate::install::builds(PINS, PLATFORM);
      let Some(first) = builds.first() else {
         misstep::bail!(
            "high couldn't list Discord's builds, so Discord wasn't installed.\n\nCheck your \
             internet connection, then open high again."
         );
      };
      let labels: Vec<String> = builds
         .iter()
         .map(|build| build_label(build, installed.as_deref()))
         .collect();
      let content = current.as_ref().map_or_else(
         || {
            format!(
               "Discord Phoenix isn't installed. high downloads the build you pick from \
                Discord's servers into {}.",
               app.display()
            )
         },
         |_| {
            format!(
               "This closes {} and replaces it in {}. Any call will end. Your login and settings stay.",
               installed.as_ref().map_or_else(|| "Discord".to_owned(), |v| format!("Discord {v}")),
               app.display()
            )
         },
      );
      let picked = match command_links("Which Discord should high install?", &content, &labels) {
         Choice::Picked(index) => index,
         Choice::Declined => return Ok(None),
         Choice::NoDialog => {
            let version = &first.package.version;
            if !ask(&format!("{content}\n\nInstall Discord {version}?")) {
               return Ok(None);
            }
            0
         },
      };
      let mut package = &builds[picked].package;
      if matches!(first.source, crate::install::Source::Pinned)
         && builds[picked].unsupported
      {
         match offer_pin(
            &package.version,
            &first.package.version,
            "Install",
            &content,
         ) {
            Choice::Picked(0) => package = &first.package,
            Choice::Picked(_) => {},
            _ => return Ok(None),
         }
      }
      if !place_discord(home, &app, package, current.as_deref())? {
         return Ok(None);
      }
      save_app(home, &app);
      Ok(Some(package.version.clone()))
   }

   fn place_discord(
      home: &Path,
      app: &Path,
      package: &crate::loaders::Package,
      current: Option<&Path>,
   ) -> misstep::Result<bool> {
      if current.is_none() && app.exists() && fs::read_dir(app)?.next().is_some() {
         misstep::bail!(
            "high couldn't identify the app in {}, so it won't replace it.",
            app.display()
         );
      }
      let version = &package.version;
      let work = app.with_file_name("app.sunbird-install");
      let staged = progress(
         &format!("Installing Discord {version}"),
         "Asking Discord's servers for the package...",
         |progress| crate::install::stage(package, &work, progress),
      );
      let placed = match staged {
         None => Ok(false),
         Some(Err(err)) => {
            Err(err.context(format!(
               "high couldn't download Discord {version}.\n\nCheck your internet connection, \
                then open high again."
            )))
         },
         Some(Ok(staged)) => {
            (|| -> misstep::Result<bool> {
               if let Some(exe) = current {
                  finish_processes(running(exe, true), true)?;
               }
               crate::install::replace(&staged, app, &work.join("old")).with_context(|| {
                  format!(
                     "high couldn't put Discord {version} in {}. Quit Discord, then try again.",
                     app.display()
                  )
               })?;
               Ok(true)
            })()
         },
      };
      let _ = fs::remove_dir_all(&work);
      if !placed? {
         return Ok(false);
      }
      // What Sunbird staged for the Discord this replaced.
      let _ = fs::remove_dir_all(home.join("discord"));
      if current.is_some() && let Err(err) = crate::discord::carry_login() {
         alert(&format!("{err:#}"));
      }
      Ok(true)
   }

   /// A command link for `build`: its version, then why it is offered.
   fn build_label(build: &crate::install::Build, installed: Option<&str>) -> String {
      let version = &build.package.version;
      let (mut title, note) = match build.source {
         crate::install::Source::Pinned => {
            let size = build.package.size.map_or_else(String::new, |size| {
               format!(", a {} MB download", size >> 20)
            });
            (
               format!("Discord {version} (recommended)"),
               format!("The build high is tested with{size}"),
            )
         },
         crate::install::Source::Latest(channel) => {
            (
               format!("Discord {version}"),
               format!("The newest build on Discord's {channel} channel"),
            )
         },
      };
      if installed == Some(version.as_str()) {
         title.push_str(", installed");
      }
      format!("{title}\n{note}")
   }

   /// Phoenix's executable in `app`, or why there is none.
   fn phoenix_exe(app: &Path) -> misstep::Result<PathBuf> {
      if let Some(exe) = crate::discord::phoenix(app) {
         return Ok(exe);
      }
      if crate::discord::client(app).is_some() {
         misstep::bail!(
            "{} holds the Electron Discord app. high runs on Discord Phoenix only.",
            app.display()
         );
      }
      misstep::bail!(
         "Discord Phoenix is not installed in {}. Install it first, then open high again.",
         app.display()
      );
   }

   fn set_restart_env(launcher: &Path, explicit_dll: Option<&Path>, no_runtime: bool) {
      let mut restart_args = Vec::new();
      if no_runtime {
         restart_args.extend("--no-runtime ".encode_utf16());
      }
      if let Some(dll) = explicit_dll {
         append_quoted(&mut restart_args, dll.as_os_str());
         restart_args.push(u16::from(b' '));
      }
      restart_args.extend("--".encode_utf16());
      // SAFETY: the launcher is single-threaded. Discord and its restart helper
      // inherit these settings with the rest of the environment.
      unsafe {
         env::set_var("SUNBIRD_RESTART_EXE", launcher);
         env::set_var("SUNBIRD_RESTART_ARGS", OsString::from_wide(&restart_args));
         if no_runtime {
            env::set_var("SUNBIRD_GATE_ONLY", "1");
         }
      }
   }

   fn launch(
      exe: &Path,
      app: &Path,
      dll: &Path,
      args: &[OsString],
   ) -> misstep::Result<()> {
      let mut command = Vec::new();
      append_quoted(&mut command, exe.as_os_str());
      for arg in args {
         command.push(u16::from(b' '));
         append_quoted(&mut command, arg);
      }
      command.push(0);

      // STARTUPINFOW is 104 bytes on x64 and only `cb` must be set.
      let mut startup = [0u64; 13];
      startup[0] = 104;
      let mut info = ProcessInformation {
         process:    ptr::null_mut(),
         thread:     ptr::null_mut(),
         process_id: 0,
         thread_id:  0,
      };
      // SAFETY: every pointer is valid for the call and the strings are
      // NUL-terminated.
      check(unsafe {
         CreateProcessW(
            wide(exe).as_ptr(),
            command.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_SUSPENDED,
            ptr::null(),
            wide(app).as_ptr(),
            startup.as_ptr().cast(),
            &raw mut info,
         ) != 0
      })?;

      let queued = queue_load(&info, &wide(dll));
      if queued.is_err() {
         // SAFETY: `info.process` is the suspended child created above.
         unsafe { TerminateProcess(info.process, 1) };
      } else {
         // SAFETY: `info.thread` is the child's suspended main thread.
         unsafe { ResumeThread(info.thread) };
      }
      // SAFETY: both handles came from CreateProcessW and are closed once.
      unsafe {
         CloseHandle(info.thread);
         CloseHandle(info.process);
      }
      queued?;
      println!(
         "started Discord (pid {}) with {}",
         info.process_id,
         dll.display()
      );
      Ok(())
   }

   /// Copies `dll` into the child and queues `LoadLibraryW` on its main
   /// thread. kernel32 sits at the same address in every process of a boot.
   fn queue_load(info: &ProcessInformation, dll: &[u16]) -> io::Result<()> {
      let size = size_of_val(dll);
      // SAFETY: `info.process` is a live process handle with full access.
      let remote = unsafe {
         VirtualAllocEx(
            info.process,
            ptr::null(),
            size,
            MEM_COMMIT_RESERVE,
            PAGE_READWRITE,
         )
      };
      check(!remote.is_null())?;
      // SAFETY: `remote` holds `size` bytes and `dll` is `size` bytes long.
      check(unsafe {
         WriteProcessMemory(
            info.process,
            remote,
            dll.as_ptr().cast(),
            size,
            ptr::null_mut(),
         ) != 0
      })?;
      // SAFETY: kernel32 is always loaded and the names are NUL-terminated.
      let load = unsafe {
         GetProcAddress(
            GetModuleHandleW(wide("kernel32.dll").as_ptr()),
            c"LoadLibraryW".as_ptr().cast(),
         )
      };
      check(!load.is_null())?;
      // SAFETY: LoadLibraryW takes one pointer argument, as an APC does.
      check(unsafe { QueueUserAPC(load, info.thread, remote as usize) } != 0)
   }

   /// Copies this launcher into `home`, adds its shortcuts once, and puts the
   /// `phoenix.dll` it carries beside it. A new version comes with a newer
   /// launcher, which the user opens or `updated` gets.
   fn install(home: &Path, app: &Path) -> misstep::Result<PathBuf> {
      fs::create_dir_all(home)?;
      let launcher = home.join("high.exe");
      // What the last install moved aside, once that launcher exited.
      let _ = fs::remove_file(home.join("high.exe.old"));
      let me = env::current_exe()?;
      if !same_file(&me, &launcher) {
         let fresh = home.join(format!("high.exe.{}.new", std::process::id()));
         fs::copy(&me, &fresh)
            .and_then(|_| replace(&launcher, &fresh))
            .with_context(|| format!("high couldn't install itself into {}.", home.display()))?;
         // Missing shortcuts never stop Discord from starting, and a shortcut
         // the user deleted stays deleted until they run the installer again.
         let _ = crate::shortcuts::sync(app, &launcher, false);
      }
      // Discord's own shortcuts start it at the access gate while this fails.
      // Routed shortcuts start the saved install, so only its are routed.
      if saved_app(home).as_deref() == Some(app) {
         let _ = crate::shortcuts::route(app, &launcher);
      }
      let dll = home.join("phoenix.dll");
      // Fails while a Discord still runs it.
      let _ = fs::remove_file(home.join("phoenix.dll.old"));
      if !fs::read(&dll).is_ok_and(|have| is_loader(&have)) {
         // Per process, so a second launch writes its own file.
         let fresh = home.join(format!("phoenix.dll.{}.new", std::process::id()));
         fs::write(&fresh, unpack_loader()?)?;
         place(&dll, &fresh, &home.join("version.txt"), VERSION)?;
      }
      Ok(dll)
   }

   /// Puts `fresh` in place of `dest`. Windows lets a running launcher or a
   /// mapped DLL be renamed but not overwritten, so `dest` moves aside to
   /// `.old`, and back when `fresh` can't take its place.
   fn replace(dest: &Path, fresh: &Path) -> io::Result<()> {
      let mut old = dest.as_os_str().to_owned();
      old.push(".old");
      let old = PathBuf::from(old);
      let _ = fs::remove_file(&old);
      let moved = dest.is_file();
      if moved {
         fs::rename(dest, &old)?;
      }
      if let Err(err) = fs::rename(fresh, dest) {
         if moved {
            let _ = fs::rename(&old, dest);
         }
         return Err(err);
      }
      // Fails while the old copy still runs; the next start removes it.
      let _ = fs::remove_file(&old);
      Ok(())
   }

   fn same_file(a: &Path, b: &Path) -> bool {
      a.canonicalize()
         .ok()
         .zip(b.canonicalize().ok())
         .is_some_and(|(a, b)| a == b)
   }

   /// Swaps the checked download in and records its version. `update` trusts
   /// `version.txt`, so the old one goes before the swap: a start that finds
   /// no stamp downloads again, while a stamp left beside a DLL it was not
   /// written for would pass for that DLL's version.
   fn place(dll: &Path, fresh: &Path, stamp: &Path, version: &str) -> misstep::Result<()> {
      if let Err(err) = fs::remove_file(stamp)
         && err.kind() != io::ErrorKind::NotFound
      {
         let _ = fs::remove_file(fresh);
         return Err(err.into());
      }
      if let Err(install) = replace(dll, fresh) {
         // A failed swap must not leave Sunbird without a DLL: the one moved
         // aside went back into place, and this launch carries on with it.
         let _ = fs::remove_file(fresh);
         if dll.is_file() {
            return Ok(());
         }
         misstep::bail!("installing phoenix.dll failed: {install}");
      }
      fs::write(stamp, version)?;
      Ok(())
   }

   /// Removes the shortcuts and `home`. Files a running Discord or launcher
   /// still holds stay until they exit, and the user is told so. Discord's
   /// shortcuts go back to the install `asked` names, else the saved one,
   /// else the official installer's.
   fn uninstall(local: &Path, home: &Path, asked: Option<&Path>) {
      /// `HKEY_CURRENT_USER`, a sign-extended predefined handle.
      const HKEY_CURRENT_USER: isize = 0x8000_0001_u32.cast_signed() as isize;
      let app = asked
         .and_then(crate::discord::app_in)
         .or_else(|| saved_app(home))
         .unwrap_or_else(|| default_app(local));
      let _ = crate::shortcuts::sync(&app, &home.join("high.exe"), true);
      // SAFETY: both strings are NUL-terminated and outlive the call. A
      // value that isn't there is not an error worth reporting.
      unsafe {
         RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Run").as_ptr(),
            wide("high").as_ptr(),
         );
      }
      match fs::remove_dir_all(home) {
         Err(err) if err.kind() != io::ErrorKind::NotFound => {
            alert(&format!(
               "The shortcuts are removed, but {} could not be deleted ({err}). Quit Discord and \
                delete it.",
               home.display()
            ));
         },
         _ => inform("high is uninstalled. Discord itself was not changed."),
      }
   }

   #[cfg(test)]
   mod tests {
      #[test]
      fn quotes_windows_arguments_for_restart() {
         for (arg, quoted) in [
            ("", r#""""#),
            ("two words", r#""two words""#),
            (r"C:\a b\", r#""C:\a b\\""#),
            (r#"a\"b"#, r#""a\\\"b""#),
         ] {
            let mut command = Vec::new();
            super::append_quoted(&mut command, arg.as_ref());
            assert_eq!(String::from_utf16(&command).unwrap(), quoted);
         }
      }

      #[test]
      fn carries_a_whole_loader() {
         assert!(super::unpack_loader().unwrap().starts_with(b"MZ"));
      }

      #[test]
      fn describes_errors_for_people() {
         use misstep::ResultExt as _;

         fn download() -> misstep::Result<()> {
            Err(std::io::Error::other("HTTP 404")).context("fetching version.json")?;
            Ok(())
         }
         let err = download().context("high couldn't download its files.").unwrap_err();
         assert_eq!(
            super::describe(&err),
            "high couldn't download its files.\n\nDetails: fetching version.json: HTTP 404"
         );
         let bare: misstep::Report = std::io::Error::other("no context").into();
         assert_eq!(super::describe(&bare), "no context");
      }

      #[test]
      fn replaces_a_file_through_old() {
         let dir = std::env::temp_dir().join(format!("sunbird-replace-{}", std::process::id()));
         let _ = std::fs::remove_dir_all(&dir);
         std::fs::create_dir_all(&dir).unwrap();
         let dest = dir.join("high.exe");
         let fresh = dir.join("high.exe.1.new");
         std::fs::write(&dest, "old").unwrap();
         std::fs::write(&fresh, "new").unwrap();
         super::replace(&dest, &fresh).unwrap();
         assert_eq!(std::fs::read_to_string(&dest).unwrap(), "new");
         assert!(!fresh.exists() && !dir.join("high.exe.old").exists());
         // Without a fresh file it fails, and the current one goes back.
         assert!(super::replace(&dest, &fresh).is_err());
         assert_eq!(std::fs::read_to_string(&dest).unwrap(), "new");
         std::fs::remove_dir_all(&dir).unwrap();
      }

      #[test]
      fn keeps_the_stamp_with_its_dll() {
         let dir = std::env::temp_dir().join(format!("sunbird-place-{}", std::process::id()));
         let _ = std::fs::remove_dir_all(&dir);
         std::fs::create_dir_all(&dir).unwrap();
         let dll = dir.join("phoenix.dll");
         let fresh = dir.join("phoenix.dll.1.new");
         let stamp = dir.join("version.txt");
         let read = |path: &std::path::Path| std::fs::read_to_string(path).unwrap();
         std::fs::write(&dll, "old").unwrap();
         std::fs::write(&stamp, "1").unwrap();
         std::fs::write(&fresh, "new").unwrap();
         super::place(&dll, &fresh, &stamp, "2").unwrap();
         assert_eq!(read(&dll), "new");
         assert_eq!(read(&stamp), "2");
         // A failed swap keeps the DLL and drops its stamp.
         super::place(&dll, &fresh, &stamp, "3").unwrap();
         assert_eq!(read(&dll), "new");
         assert!(!stamp.exists());
         // A stamp that can't be cleared stops the swap.
         std::fs::create_dir(&stamp).unwrap();
         std::fs::write(stamp.join("kept"), "").unwrap();
         std::fs::write(&fresh, "newer").unwrap();
         assert!(super::place(&dll, &fresh, &stamp, "3").is_err());
         assert_eq!(read(&dll), "new");
         assert!(!fresh.exists());
         std::fs::remove_dir_all(&dir).unwrap();
      }

      #[test]
      fn reads_and_saves_the_channel() {
         use super::Channel;

         assert_eq!(Channel::from_conf(""), Channel::Stable);
         assert_eq!(
            Channel::from_conf("auto_update=true\r\nchannel = prerelease\r\n"),
            Channel::Prerelease
         );
         assert_eq!(Channel::from_conf("channel=nightly\n"), Channel::Stable);
         assert_eq!(
            super::with_channel("onboarded=true\nchannel=stable\n", Channel::Prerelease),
            "onboarded=true\nchannel=prerelease\n"
         );
         assert_eq!(Channel::Stable.base("https://a.test"), "https://a.test");
         assert_eq!(
            Channel::Prerelease.base("https://a.test"),
            "https://a.test/prerelease"
         );
         assert_eq!(
            Channel::of_version("2026.12.07.1200-abc1234-pre.3"),
            Channel::Prerelease
         );
         assert_eq!(
            Channel::of_version("2026.12.07.1200-abc1234"),
            Channel::Stable
         );
         let args = |list: &[&str]| {
            list
               .iter()
               .map(std::ffi::OsString::from)
               .collect::<Vec<_>>()
               .into_iter()
               .peekable()
         };
         let mut given = args(&["--channel", "prerelease", "--uninstall"]);
         assert_eq!(
            super::channel_arg(&mut given).unwrap(),
            Some(Channel::Prerelease)
         );
         assert_eq!(given.next().as_deref(), Some("--uninstall".as_ref()));
         assert_eq!(super::channel_arg(&mut args(&["--", "x"])).unwrap(), None);
         assert!(super::channel_arg(&mut args(&["--channel", "beta"])).is_err());
         assert!(super::channel_arg(&mut args(&["--channel"])).is_err());

         let mut given = args(&["--discord", "C:\\Canary", "--", "x"]);
         assert_eq!(
            super::discord_arg(&mut given).unwrap(),
            Some("C:\\Canary".into())
         );
         assert_eq!(given.next().as_deref(), Some("--".as_ref()));
         assert_eq!(super::discord_arg(&mut args(&["x.dll"])).unwrap(), None);
         assert!(super::discord_arg(&mut args(&["--discord"])).is_err());
         assert!(super::discord_arg(&mut args(&["--discord", ""])).is_err());
      }

      #[test]
      fn takes_a_wait_pid() {
         let args = |list: &[&str]| {
            list
               .iter()
               .map(std::ffi::OsString::from)
               .collect::<Vec<_>>()
               .into_iter()
               .peekable()
         };
         let mut given = args(&["--wait-pid", "4242", "--uninstall"]);
         assert_eq!(super::wait_pid(&mut given).unwrap(), Some(4242));
         assert_eq!(given.next().as_deref(), Some("--uninstall".as_ref()));
         assert_eq!(super::wait_pid(&mut args(&["--", "x"])).unwrap(), None);
         assert!(super::wait_pid(&mut args(&["--wait-pid", "nope"])).is_err());
         assert!(super::wait_pid(&mut args(&["--wait-pid"])).is_err());
      }

      #[test]
      fn replacement_closes_only_the_target_discord_and_its_helpers() {
         use std::{fs, os::windows::process::CommandExt as _, process::Command};

         let root = std::env::temp_dir().join(format!("sunbird-busy-{}", std::process::id()));
         let app = root.join("app");
         let staged = root.join("staged");
         fs::create_dir_all(&app).unwrap();
         fs::create_dir_all(&staged).unwrap();
         let exe = app.join("Discord.exe");
         let spawn = |path: &std::path::Path| {
            let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
            fs::copy(system.join(r"System32\ping.exe"), path).unwrap();
            Command::new(path)
               .args(["-n", "8", "127.0.0.1"])
               .creation_flags(0x0800_0000)
               .stdout(std::process::Stdio::null())
               .spawn()
               .unwrap()
         };
         let mut client = spawn(&exe);
         let mut helper = spawn(&app.join("discord_media.exe"));
         let mut other = spawn(&root.join("Discord.exe"));
         assert!(client.try_wait().unwrap().is_none());
         super::finish_processes(super::running(&exe, true), true).unwrap();
         assert!(client.try_wait().unwrap().is_some());
         assert!(helper.try_wait().unwrap().is_some());
         assert!(other.try_wait().unwrap().is_none());
         other.kill().unwrap();
         other.wait().unwrap();
         crate::install::replace(&staged, &app, &root.join("old")).unwrap();
         fs::remove_dir_all(root).unwrap();
      }

      #[test]
      fn waits_for_a_process_to_exit() {
         let started = std::time::Instant::now();
         super::wait_for_exit(u32::MAX, std::time::Duration::from_secs(15));
         assert!(started.elapsed() < std::time::Duration::from_secs(1));
         let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping -n 2 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
         super::wait_for_exit(child.id(), std::time::Duration::from_secs(15));
         assert!(child.try_wait().unwrap().is_some());
      }

   }
}
