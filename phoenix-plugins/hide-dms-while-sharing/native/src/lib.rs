//! Keeps Discord's windows out of screen captures while a DM is open in them.
//! `WDA_EXCLUDEFROMCAPTURE` leaves them on the user's own screen, and captures
//! show what is behind, so a blurred stand-in waits right behind each one.
//!
//! The hiding happens in the draw callback, before the frame with the DM is
//! presented. Showing again waits until the DM is long off the screen.
//!
//! high runs the exports on a fiber of wasmtime's, so they leave the window
//! work to this library's own thread and wait for it.

#![cfg(all(windows, target_arch = "x86_64"))]

pub mod picture;
mod win;

use std::{
   collections::HashSet,
   ffi::c_void,
   panic::AssertUnwindSafe,
   sync::{
      Arc, Condvar, Mutex, MutexGuard, PoisonError,
      atomic::{AtomicBool, Ordering},
      mpsc::{Receiver, Sender, channel},
   },
   time::{Duration, Instant},
};

/// `reply(slot, bytes, len)` copies the bytes.
pub type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);
pub type DrawCallback = unsafe extern "C" fn(renderer: usize, entering: i32);

/// The start of high's `Api`, up to what this library calls. high's own is
/// gone once `sunbird_native_init` returns, so it is copied.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Api {
   pub version:      u32,
   pub context:      usize,
   pub log:          unsafe extern "C" fn(usize, u32, *const u8, usize),
   pub hook:         unsafe extern "C" fn(usize, *mut c_void, *mut c_void, *mut *mut c_void) -> i32,
   pub unhook:       unsafe extern "C" fn(usize, *mut c_void) -> i32,
   pub query:        unsafe extern "C" fn(usize, *const u8, usize, Reply, *mut c_void) -> i32,
   pub observe_draw: unsafe extern "C" fn(usize, Option<DrawCallback>) -> i32,
}

/// How long after leaving a DM viewers see Discord again.
const LINGER: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Share {
   Off,
   Dms,
   All,
}

struct State {
   share:  Share,
   dms:    HashSet<u64>,
   /// The channel drawn last, and whether the open chat is a DM.
   drawn:  Option<u64>,
   dm:     bool,
   hidden: bool,
   /// When to show again.
   until:  Option<Instant>,
   failed: bool,
   /// Hidden, but the windows are left to this library's thread.
   owed:   bool,
   stop:   Arc<AtomicBool>,
   /// Closes once the thread put everything back.
   ended:  Receiver<()>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Told when nothing is owed any more.
static PAID: Condvar = Condvar::new();
/// How long an export waits for the thread, which answers within a tick.
const PATIENCE: Duration = Duration::from_millis(500);
static API: Mutex<Option<Api>> = Mutex::new(None);
/// Read on every frame, so nothing is locked while nobody shares.
static SHARING: AtomicBool = AtomicBool::new(false);

fn state() -> MutexGuard<'static, Option<State>> {
   STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
   std::panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

impl State {
   /// Hides when it should, and else plans to show again. `here` hides on
   /// this very thread, and otherwise it is owed.
   fn settle(&mut self, here: bool) {
      let hide = self.share == Share::All || self.share == Share::Dms && self.dm;
      if hide {
         self.until = None;
         if !self.hidden {
            self.hidden = true;
            self.owed = !here;
            if here {
               self.failed = !win::exclude(true);
            }
         }
      } else if self.hidden && self.until.is_none() {
         self.until = Some(Instant::now() + LINGER);
      }
   }

   fn show(&mut self) {
      self.hidden = false;
      self.until = None;
      self.owed = false;
      win::exclude(false);
   }
}

unsafe extern "C" fn keep(slot: *mut c_void, bytes: *const u8, len: usize) {
   // SAFETY: `slot` is `drawn`'s, and high passes `len` bytes.
   unsafe { *slot.cast::<Vec<u8>>() = std::slice::from_raw_parts(bytes, len).to_vec() };
}

fn api() -> Option<Api> {
   *API.lock().unwrap_or_else(PoisonError::into_inner)
}

/// high's answer to `what`.
fn ask(what: &[u8]) -> Option<Vec<u8>> {
   let api = api()?;
   let mut text = Vec::<u8>::new();
   // SAFETY: as documented on high's side.
   (unsafe { (api.query)(api.context, what.as_ptr(), what.len(), keep, (&raw mut text).cast()) } == 0).then_some(())?;
   Some(text)
}

/// The channel in the frame about to be drawn.
fn drawn() -> Option<u64> {
   std::str::from_utf8(&ask(b"channel")?).ok()?.parse().ok()
}

unsafe extern "C" fn on_draw(_renderer: usize, entering: i32) {
   if entering == 0 || !SHARING.load(Ordering::Acquire) {
      return;
   }
   guard((), || {
      let now = drawn();
      let mut state = state();
      let Some(state) = state.as_mut() else { return };
      if now.is_some() && now != state.drawn {
         state.drawn = now;
         state.dm = now.is_some_and(|channel| state.dms.contains(&channel));
         state.settle(true);
      }
   });
}

/// Keeps the stand-ins behind Discord's windows until `stop`, and then puts
/// everything back.
fn run(stop: &AtomicBool, _ended: Sender<()>) {
   let mut stand_ins = win::StandIns::new();
   while !stop.load(Ordering::Acquire) {
      let (sharing, hidden) = {
         let mut state = state();
         state.as_mut().map_or((false, false), |state| {
            if state.until.is_some_and(|until| Instant::now() >= until) {
               state.show();
            }
            if state.hidden && !win::exclude(true) {
               state.failed = true;
            }
            state.owed = false;
            PAID.notify_all();
            (state.share != Share::Off, state.hidden)
         })
      };
      stand_ins.tick(sharing || hidden, hidden);
      win::wait(if sharing || hidden { 15 } else { 250 });
   }
   win::exclude(false);
}

/// # Safety
///
/// `api` is high's, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
   guard(-1, || {
      // SAFETY: high's table, whole while this runs.
      let Some(api) = (unsafe { api.as_ref() }) else { return -1 };
      *API.lock().unwrap_or_else(PoisonError::into_inner) = Some(*api);
      WATCHING.store(false, Ordering::Release);
      // Says this draws nothing behind Discord's own surfaces, which a draw
      // callback would otherwise imply to a theme with a shader.
      ask(b"backdrop");
      let stop = Arc::new(AtomicBool::new(false));
      let theirs = Arc::clone(&stop);
      let (ends, ended) = channel();
      if std::thread::Builder::new().name("hide-dms".to_owned()).spawn(move || guard((), || run(&theirs, ends))).is_err() {
         return -1;
      }
      *state() = Some(State {
         share: Share::Off,
         dms: HashSet::new(),
         drawn: None,
         dm: false,
         hidden: false,
         until: None,
         failed: false,
         owed: false,
         stop,
         ended,
      });
      0
   })
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
   guard((), || {
      SHARING.store(false, Ordering::Release);
      let state = state().take();
      if let Some(state) = state {
         state.stop.store(true, Ordering::Release);
         win::wake();
         let _ = state.ended.recv_timeout(PATIENCE);
      }
      *API.lock().unwrap_or_else(PoisonError::into_inner) = None;
   });
}

/// Runs `f` on the state and `arg` as text, waits for what that owes, and
/// replies `ok`, or `failed` when Windows refused to hide a window.
unsafe fn answer(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void, f: impl FnOnce(&mut State, &str)) {
   let said = guard("failed", || {
      let text = if arg.is_null() {
         String::new()
      } else {
         // SAFETY: `arg` holds `len` bytes.
         String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(arg, len) }).into_owned()
      };
      let mut held = state();
      let Some(state) = held.as_mut() else { return "failed" };
      f(state, &text);
      win::wake();
      let owed = |state: &mut Option<State>| state.as_ref().is_some_and(|state| state.owed);
      let (held, late) = PAID.wait_timeout_while(held, PATIENCE, owed).unwrap_or_else(PoisonError::into_inner);
      let fine = held.as_ref().is_some_and(|state| !state.failed);
      if fine && !late.timed_out() { "ok" } else { "failed" }
   });
   // SAFETY: `reply` takes `slot`.
   unsafe { reply(slot, said.as_ptr(), said.len()) };
}

/// Takes `off`, `dms` or `all`. Replies `ok`, or `failed` when Windows refuses.
///
/// # Safety
///
/// `arg` holds `len` bytes, and `reply` takes `slot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn share(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
   let now = drawn();
   let set = |state: &mut State, text: &str| {
      let share = match text {
         "all" => Share::All,
         "dms" => Share::Dms,
         _ => Share::Off,
      };
      let begins = state.share == Share::Off && share != Share::Off;
      state.share = share;
      if begins {
         state.drawn = now;
         state.dm = now.is_some_and(|channel| state.dms.contains(&channel));
         state.failed = false;
      }
      state.settle(false);
      SHARING.store(share != Share::Off, Ordering::Release);
   };
   // SAFETY: as above.
   unsafe { answer(arg, len, reply, slot, set) };
   // Asking again while it already runs would do no harm but wakes high's
   // backdrop check.
   if let Some(api) = api()
      && SHARING.load(Ordering::Acquire) != WATCHING.swap(SHARING.load(Ordering::Acquire), Ordering::AcqRel)
   {
      let callback = SHARING.load(Ordering::Acquire).then_some(on_draw as DrawCallback);
      // SAFETY: `on_draw` stays mapped.
      unsafe { (api.observe_draw)(api.context, callback) };
   }
}

/// Whether high runs [`on_draw`].
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Takes the ids of every DM, one a line.
///
/// # Safety
///
/// As [`share`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chats(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
   let set = |state: &mut State, text: &str| {
      state.dms = text.lines().filter_map(|id| id.parse().ok()).collect();
      // The open chat may turn out to be one of them.
      if state.drawn.is_some_and(|channel| state.dms.contains(&channel)) && !state.dm {
         state.dm = true;
         state.settle(false);
      }
   };
   // SAFETY: as above.
   unsafe { answer(arg, len, reply, slot, set) };
}

/// Takes `dm` or `server`, what the open chat is by Discord's cache.
///
/// # Safety
///
/// As [`share`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn open(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
   let set = |state: &mut State, text: &str| {
      state.dm = text == "dm";
      state.settle(false);
   };
   // SAFETY: as above.
   unsafe { answer(arg, len, reply, slot, set) };
}
