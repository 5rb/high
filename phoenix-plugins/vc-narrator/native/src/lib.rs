//! Speaks a line through Windows' own speech (SAPI), on a thread of its own so
//! Discord never waits for it.

#![cfg(all(windows, target_arch = "x86_64"))]

use std::{
   ffi::c_void,
   panic::AssertUnwindSafe,
   ptr,
   sync::{
      Mutex, PoisonError,
      mpsc::{Receiver, Sender, channel},
   },
};

/// `reply(slot, bytes, len)` copies the bytes.
pub type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);

/// Lines waiting. A burst past this is dropped, not read out minutes later.
const WAITING: usize = 5;

struct Line {
   volume: u16,
   rate:   i32,
   text:   Vec<u16>,
}

static LINES: Mutex<Option<Sender<Line>>> = Mutex::new(None);
static QUEUED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

/// `SpVoice` and `ISpVoice`, from `sapi.h`.
const VOICE: Guid = Guid(0x9674_9377, 0x3391, 0x11D2, [0x9E, 0xE3, 0x00, 0xC0, 0x4F, 0x79, 0x73, 0x96]);
const IVOICE: Guid = Guid(0x6C44_DF74, 0x72B9, 0x4992, [0xA1, 0xEC, 0xEF, 0x99, 0x6E, 0x04, 0x22, 0xD4]);
/// Reads `<` as text, not as markup.
const NOT_MARKUP: u32 = 16;

#[link(name = "ole32")]
unsafe extern "system" {
   fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
   fn CoUninitialize();
   fn CoCreateInstance(class: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
}

/// Method `at` of a COM object's table.
unsafe fn method<T: Copy>(object: *mut c_void, at: usize) -> T {
   // SAFETY: the caller names a method the interface has, with its type.
   unsafe { std::mem::transmute_copy(&*(*object.cast::<*const *const c_void>()).add(at)) }
}

type Release = unsafe extern "system" fn(*mut c_void) -> u32;
type Speak = unsafe extern "system" fn(*mut c_void, *const u16, u32, *mut u32) -> i32;
type SetRate = unsafe extern "system" fn(*mut c_void, i32) -> i32;
type SetVolume = unsafe extern "system" fn(*mut c_void, u16) -> i32;

fn run(lines: &Receiver<Line>) {
   // SAFETY: COM belongs to this thread, and every method is `ISpVoice`'s.
   unsafe {
      let entered = CoInitializeEx(ptr::null_mut(), 0) >= 0;
      let mut voice = ptr::null_mut();
      let made = CoCreateInstance(&VOICE, ptr::null_mut(), 1, &IVOICE, &raw mut voice) >= 0 && !voice.is_null();
      while let Ok(line) = lines.recv() {
         QUEUED.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
         if made {
            method::<SetRate>(voice, 28)(voice, line.rate);
            method::<SetVolume>(voice, 30)(voice, line.volume);
            method::<Speak>(voice, 20)(voice, line.text.as_ptr(), NOT_MARKUP, ptr::null_mut());
         }
      }
      if made {
         method::<Release>(voice, 2)(voice);
      }
      if entered {
         CoUninitialize();
      }
   }
}

fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
   std::panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// SAPI's speed, from -10 for a third to 10 for three times.
fn rate(times: f64) -> i32 {
   (times.clamp(1.0 / 3.0, 3.0).log(3.0) * 10.0).round() as i32
}

/// high passes its API, which this library has no use for.
#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_init(_api: *const c_void) -> i32 {
   guard(-1, || {
      let (send, receive) = channel();
      std::thread::spawn(move || guard((), || run(&receive)));
      QUEUED.store(0, std::sync::atomic::Ordering::Release);
      *LINES.lock().unwrap_or_else(PoisonError::into_inner) = Some(send);
      0
   })
}

/// The thread ends after the line it is saying.
#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
   guard((), || *LINES.lock().unwrap_or_else(PoisonError::into_inner) = None);
}

/// Takes `volume rate`, a line break and the text. Replies `1` when it will be said.
///
/// # Safety
///
/// `arg` holds `len` bytes, and `reply` takes `slot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn speak(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
   let said = guard(false, || {
      if arg.is_null() {
         return false;
      }
      // SAFETY: as above.
      let arg = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(arg, len) });
      let Some((head, text)) = arg.split_once('\n') else { return false };
      let mut head = head.split(' ');
      let volume = head.next().and_then(|volume| volume.parse().ok()).unwrap_or(100_u16).min(100);
      let times = head.next().and_then(|times| times.parse().ok()).unwrap_or(1.0);
      let text = text.replace('\0', "").encode_utf16().chain([0]).collect();
      let lines = LINES.lock().unwrap_or_else(PoisonError::into_inner);
      let Some(lines) = lines.as_ref() else { return false };
      if QUEUED.fetch_add(1, std::sync::atomic::Ordering::AcqRel) >= WAITING {
         QUEUED.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
         return false;
      }
      lines.send(Line { volume, rate: rate(times), text }).is_ok()
   });
   // SAFETY: as above.
   unsafe { reply(slot, if said { "1" } else { "0" }.as_ptr(), 1) };
}

/// How many lines wait to be said.
#[must_use]
pub fn waiting() -> usize {
   QUEUED.load(std::sync::atomic::Ordering::Acquire)
}
