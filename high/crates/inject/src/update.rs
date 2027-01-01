//! Finds, downloads and starts a newer high. Nothing is downloaded before the
//! user says yes, and whatever goes wrong, Discord starts with the high that
//! is there.
//!
//! The newest release on GitHub says its version, and the size and SHA-256 of
//! its `high.exe`. Those come from the same place as the file, so they catch a
//! broken download, not someone who can publish releases.

use std::{
   ffi::OsString,
   fs,
   io,
   path::{
      Path,
      PathBuf,
   },
   process::Command,
   sync::mpsc,
   thread,
   time::{
      Duration,
      SystemTime,
      UNIX_EPOCH,
   },
};

use misstep::ResultExt as _;
use serde_json::Value;
use sha2::{
   Digest as _,
   Sha256,
};

use crate::install::Progress;

/// This launcher's release, such as `1.1.0`. A build without `HIGH_RELEASE`
/// never looks for updates.
pub const RELEASE: Option<&str> = option_env!("HIGH_RELEASE");
const LATEST: &str = "https://api.github.com/repos/5rb/high/releases/latest";
const FILES: &str = "https://github.com/5rb/high/releases/download/";
const NAME: &str = "high.exe";
/// Set for the launcher an update starts, which then doesn't look again.
const UPDATED: &str = "HIGH_UPDATED";

const HOUR: u64 = 60 * 60;
/// Between two looks, so that not every start of Discord asks GitHub.
const LOOK_EVERY: u64 = 6 * HOUR;
/// Before a version the user said no to is offered again.
const ASK_AGAIN: u64 = 72 * HOUR;
/// What a start of Discord waits for GitHub at most.
const PATIENCE: Duration = Duration::from_secs(4);

#[derive(Debug, PartialEq, Eq)]
pub struct Update {
   pub version: String,
   url:         String,
   size:        u64,
   sha256:      String,
}

/// `1.2.3` or `v1.2.3` as numbers.
fn parts(version: &str) -> Option<Vec<u64>> {
   version
      .strip_prefix('v')
      .unwrap_or(version)
      .split('.')
      .map(|part| part.parse().ok())
      .collect()
}

/// The update `release`, GitHub's answer, holds for a high of version `have`.
fn newer(release: &str, have: &str) -> Option<Update> {
   let release: Value = serde_json::from_str(release).ok()?;
   let tag = release["tag_name"].as_str()?;
   if parts(tag)? <= parts(have)? {
      return None;
   }
   let file = release["assets"]
      .as_array()?
      .iter()
      .find(|file| file["name"] == NAME)?;
   let url = file["browser_download_url"].as_str()?;
   let sha256 = file["digest"].as_str()?.strip_prefix("sha256:")?;
   if !url.starts_with(FILES) || sha256.len() != 64 {
      return None;
   }
   Some(Update {
      version: tag.strip_prefix('v').unwrap_or(tag).to_owned(),
      url:     url.to_owned(),
      size:    file["size"].as_u64()?,
      sha256:  sha256.to_ascii_lowercase(),
   })
}

/// When GitHub was last asked, and the version the user said no to and when.
#[derive(Debug, Default, PartialEq, Eq)]
struct Notes {
   looked:   u64,
   declined: Option<(String, u64)>,
}

impl Notes {
   fn path(home: &Path) -> PathBuf {
      home.join("update.txt")
   }

   fn read(home: &Path) -> Self {
      let text = fs::read_to_string(Self::path(home)).unwrap_or_default();
      let mut words = text.split_whitespace();
      let looked = words.next().and_then(|word| word.parse().ok()).unwrap_or(0);
      let declined = words
         .next()
         .zip(words.next())
         .and_then(|(version, at)| Some((version.to_owned(), at.parse().ok()?)));
      Self { looked, declined }
   }

   /// Notes that can't be kept only mean asking sooner.
   fn write(&self, home: &Path) {
      let mut text = self.looked.to_string();
      if let Some((version, at)) = &self.declined {
         text += &format!(" {version} {at}");
      }
      let _ = fs::write(Self::path(home), text);
   }

   /// A clock set back must not stop the looking, so a later time is old.
   const fn past(at: u64, wait: u64, now: u64) -> bool {
      now < at || now - at >= wait
   }

   fn may_offer(&self, version: &str, now: u64) -> bool {
      self
         .declined
         .as_ref()
         .is_none_or(|(declined, at)| declined != version || Self::past(*at, ASK_AGAIN, now))
   }
}

fn now() -> u64 {
   SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .map_or(0, |since| since.as_secs())
}

/// A newer high to offer now, if GitHub has one and it is time to ask.
pub fn find(home: &Path) -> Option<Update> {
   let have = RELEASE?;
   if std::env::var_os(UPDATED).is_some() {
      // Discord inherits the environment, and its restarts come back here.
      // SAFETY: the launcher is single-threaded.
      unsafe { std::env::remove_var(UPDATED) };
      return None;
   }
   let mut notes = Notes::read(home);
   let now = now();
   if !Notes::past(notes.looked, LOOK_EVERY, now) {
      return None;
   }
   notes.looked = now;
   notes.write(home);
   let (answer, asked) = mpsc::channel();
   thread::spawn(move || {
      let _ = answer.send(crate::http::text(LATEST, PATIENCE));
   });
   let release = asked.recv_timeout(PATIENCE).ok()?.ok()?;
   newer(&release, have).filter(|update| notes.may_offer(&update.version, now))
}

/// The user said no to `update`.
pub fn declined(home: &Path, update: &Update) {
   let mut notes = Notes::read(home);
   notes.declined = Some((update.version.clone(), now()));
   notes.write(home);
}

/// Downloads `update` into `home` and checks it.
pub fn download(home: &Path, update: &Update, progress: &Progress) -> misstep::Result<PathBuf> {
   let fresh = home.join(format!("high.exe.{}.update", std::process::id()));
   let result = fs::create_dir_all(home)
      .context("creating high's folder")
      .map_err(Into::into)
      .and_then(|()| {
         crate::http::download(
            &update.url,
            &fresh,
            Duration::from_secs(20),
            &progress.cancel,
            |received, _| {
               progress.downloading("", received, Some(update.size));
               Ok(())
            },
         )
      })
      .and_then(|()| check(&fresh, update));
   if result.is_err() {
      let _ = fs::remove_file(&fresh);
   }
   result.map(|()| fresh)
}

fn check(file: &Path, update: &Update) -> misstep::Result<()> {
   let bytes = fs::read(file).context("reading the download")?;
   let sha256: String = Sha256::digest(&bytes)
      .iter()
      .map(|byte| format!("{byte:02x}"))
      .collect();
   if bytes.len() as u64 != update.size || sha256 != update.sha256 || !bytes.starts_with(b"MZ") {
      misstep::bail!("the download is not the file GitHub lists");
   }
   Ok(())
}

/// Puts `fresh` in place of `launcher` and starts it with `args`. When either
/// fails, the old launcher is back.
pub fn switch(launcher: &Path, fresh: &Path, args: &[OsString]) -> io::Result<()> {
   let old = launcher.with_file_name("high.exe.before");
   let _ = fs::remove_file(&old);
   let had = launcher.is_file();
   // Windows renames a running program but doesn't overwrite it.
   if had {
      fs::rename(launcher, &old)?;
   }
   let started = fs::rename(fresh, launcher)
      .and_then(|()| Command::new(launcher).args(args).env(UPDATED, "1").spawn());
   if let Err(err) = started {
      if had {
         let _ = fs::remove_file(launcher);
         fs::rename(&old, launcher)?;
      }
      let _ = fs::remove_file(fresh);
      return Err(err);
   }
   Ok(())
}

/// Removes what an earlier update moved aside, once that launcher ended.
pub fn clean(home: &Path) {
   let _ = fs::remove_file(home.join("high.exe.before"));
}

#[cfg(test)]
mod tests {
   use super::*;

   const SHA: &str = "1659d5784fc13b6ccd8bb1c5faa5bebf425b77508bde4d8748b85d694e8b5a67";

   fn release(tag: &str, url: &str, digest: &str) -> String {
      serde_json::json!({ "tag_name": tag, "assets": [
         { "name": "notes.txt", "size": 1, "digest": "sha256:0", "browser_download_url": url },
         { "name": "high.exe", "size": 9, "digest": digest, "browser_download_url": url },
      ] })
      .to_string()
   }

   fn folder(name: &str) -> PathBuf {
      let dir = std::env::temp_dir().join(format!("high-update-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&dir);
      fs::create_dir_all(&dir).unwrap();
      dir
   }

   #[test]
   fn offers_only_a_newer_release_from_its_own_page() {
      let url = format!("{FILES}v1.10.0/high.exe");
      let digest = format!("sha256:{SHA}");
      let good = release("v1.10.0", &url, &digest);
      assert_eq!(newer(&good, "1.9.0").unwrap().version, "1.10.0");
      for have in ["1.10.0", "1.10.1", "2.0.0"] {
         assert_eq!(newer(&good, have), None, "{have}");
      }
      assert_eq!(newer(&release("v1.10.0", "https://example.com/high.exe", &digest), "1.9.0"), None);
      assert_eq!(newer(&release("v1.10.0", &url, "md5:1"), "1.9.0"), None);
      assert_eq!(newer(&release("nightly", &url, &digest), "1.9.0"), None);
      assert_eq!(newer("<html>", "1.9.0"), None);
   }

   #[test]
   fn a_no_is_remembered_for_that_version() {
      let home = folder("notes");
      assert_eq!(Notes::read(&home), Notes::default());
      let notes = Notes { looked: 1000, declined: Some(("1.2.0".to_owned(), 1000)) };
      notes.write(&home);
      assert_eq!(Notes::read(&home), notes);
      assert!(!notes.may_offer("1.2.0", 1000 + HOUR));
      assert!(notes.may_offer("1.2.0", 1000 + ASK_AGAIN));
      assert!(notes.may_offer("1.3.0", 1000 + HOUR));
      assert!(!Notes::past(1000, LOOK_EVERY, 1000 + HOUR));
      assert!(Notes::past(1000, LOOK_EVERY, 1000 + LOOK_EVERY));
      assert!(Notes::past(1000, LOOK_EVERY, 10));
      fs::write(Notes::path(&home), "nonsense").unwrap();
      assert_eq!(Notes::read(&home), Notes::default());
      fs::remove_dir_all(&home).unwrap();
   }

   #[test]
   fn a_wrong_download_is_refused() {
      let home = folder("check");
      let file = home.join("x");
      let bytes = b"MZ program";
      let sha256 = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
      let update = Update { version: "1".into(), url: String::new(), size: 10, sha256 };
      fs::write(&file, bytes).unwrap();
      check(&file, &update).unwrap();
      fs::write(&file, b"MZ progrom").unwrap();
      assert!(check(&file, &update).is_err());
      fs::write(&file, b"MZ prog").unwrap();
      assert!(check(&file, &update).is_err());
      fs::remove_dir_all(&home).unwrap();
   }

   #[test]
   fn switches_a_running_launcher_and_starts_the_new_one() {
      let home = folder("switch");
      let launcher = home.join("high.exe");
      let fresh = home.join("fresh");
      // A program that stays open while it is replaced, as the launcher does.
      let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
      fs::copy(system.join("PING.EXE"), &launcher).unwrap();
      let mut running = Command::new(&launcher)
         .args(["-n", "30", "127.0.0.1"])
         .stdout(std::process::Stdio::null())
         .spawn()
         .unwrap();
      fs::copy(system.join("cmd.exe"), &fresh).unwrap();
      let args = ["/d", "/c", ">started.txt echo %HIGH_UPDATED%"].map(OsString::from);
      let here = std::env::current_dir().unwrap();
      let note = here.join("started.txt");
      switch(&launcher, &fresh, &args).unwrap();
      let started = std::time::Instant::now();
      while !fs::read_to_string(&note).is_ok_and(|text| text.trim() == "1") {
         assert!(started.elapsed() < Duration::from_secs(10), "the new one did not start");
         thread::sleep(Duration::from_millis(50));
      }
      fs::remove_file(&note).unwrap();
      assert!(!fresh.exists());
      running.kill().unwrap();
      running.wait().unwrap();
      thread::sleep(Duration::from_millis(300));
      clean(&home);
      assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
      fs::remove_dir_all(&home).unwrap();
   }

   #[test]
   fn an_update_that_does_not_start_puts_the_old_one_back() {
      let home = folder("back");
      let (launcher, fresh) = (home.join("high.exe"), home.join("fresh"));
      fs::write(&launcher, "old").unwrap();
      fs::write(&fresh, "not a program").unwrap();
      assert!(switch(&launcher, &fresh, &[]).is_err());
      assert_eq!(fs::read_to_string(&launcher).unwrap(), "old");
      assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
      fs::remove_dir_all(&home).unwrap();
   }

   /// Asks the real page and downloads the real file, with `HIGH_ONLINE` set.
   #[test]
   fn gets_the_published_high() {
      if std::env::var_os("HIGH_ONLINE").is_none() {
         return;
      }
      let home = folder("online");
      let release = crate::http::text(LATEST, PATIENCE).unwrap();
      let update = newer(&release, "1.0.0").expect("a release newer than 1.0.0");
      assert_eq!(newer(&release, &update.version), None);
      let file = download(&home, &update, &Progress::default()).unwrap();
      assert_eq!(fs::metadata(&file).unwrap().len(), update.size);
      println!("downloaded {} of {} bytes", update.version, update.size);
      fs::remove_dir_all(&home).unwrap();
   }
}
