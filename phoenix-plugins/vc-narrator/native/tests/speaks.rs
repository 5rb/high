//! Speaks at volume 0, so nothing is heard.

use std::{ffi::c_void, time::{Duration, Instant}};

use vc_narrator_native::{speak, sunbird_native_init, sunbird_native_unload, waiting};

#[path = "../../src/phrase.rs"]
mod phrase;

unsafe extern "C" fn reply(slot: *mut c_void, bytes: *const u8, _: usize) {
   unsafe { *slot.cast::<u8>() = *bytes };
}

fn say(text: &str) -> bool {
   let mut out = 0_u8;
   unsafe { speak(text.as_ptr(), text.len(), reply, (&raw mut out).cast()) };
   out == b'1'
}

#[test]
fn takes_time_to_say_a_line() {
   assert!(!say("0 1\nbefore it starts"));
   assert_eq!(sunbird_native_init(std::ptr::null()), 0);
   let started = Instant::now();
   assert!(say("0 1\nSomeone joined the <voice> channel") && say("0 3\nand left"));
   while waiting() > 0 {
      assert!(started.elapsed() < Duration::from_secs(20), "stuck");
      std::thread::sleep(Duration::from_millis(20));
   }
   // The second line only leaves the queue once the first was spoken.
   println!("spoke for {:?}", started.elapsed());
   assert!(started.elapsed() > Duration::from_millis(700), "Windows said nothing");
   sunbird_native_unload();
   assert!(!say("0 1\nafter"));
}

#[test]
fn says_only_what_concerns_you() {
   use phrase::moved;
   assert_eq!(moved(None, Some(1), Some(1), false), Some(("join", 1)));
   assert_eq!(moved(Some(1), None, Some(1), false), Some(("leave", 1)));
   assert_eq!(moved(Some(1), Some(2), Some(1), false), Some(("move", 2)));
   assert_eq!(moved(Some(2), Some(3), Some(1), false), None);
   assert_eq!(moved(None, Some(2), None, false), None);
   assert_eq!(moved(Some(1), Some(1), Some(1), false), None);
   assert_eq!(moved(Some(1), None, None, true), Some(("leave", 1)));
}

#[test]
fn fills_in_names() {
   use phrase::fill;
   assert_eq!(fill("{{USER}} moved to {{CHANNEL}}", "✨ محمد ✨", "🔊 General", false), "محمد moved to General");
   assert_eq!(fill("{{USER}} joined", "محمد", "", true), "Someone joined");
   assert_eq!(fill("{{USER}} muted", "", "", false), "muted");
}
