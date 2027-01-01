//! Leaves out the filters Discord puts on your microphone: noise removal, echo
//! removal and the bass cut. Discord's automatic gain stays, so your volume is
//! what it was, until the user has that left out too. Only when the user switches the tone on does it change
//! the sound itself, right before Discord encodes it.
//!
//! The functions are found by the code in them. On a Discord build where any
//! is missing, nothing changes.

#![cfg(all(windows, target_arch = "x86_64"))]

#[path = "../../../better-microphone/native/src/image.rs"]
pub mod image;
pub mod tone;

use std::{
   ffi::c_void,
   panic::AssertUnwindSafe,
   ptr,
   sync::{
      Mutex, PoisonError, RwLock,
      atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering},
   },
   time::Duration,
};

use image::{Image, pattern};
use tone::Tone;

const ABI_VERSION: u32 = 1;
const ENGINE: &str = "discord_media_core.dll";
/// In the settings the engine takes: whether echo removal and the automatic
/// gain are on, and the strength of noise removal, 0xFF for none.
const ECHO: usize = 0xEC;
const GAIN: usize = 0xED;
const NOISE: usize = 0xFA;
/// In what the sound processor takes: whether the bass cut is on.
const CUT: usize = 0x6C;

/// The start of what `sunbird_native_init` receives, laid out as high's
/// `phoenix_runtime::native::Api`. This library uses nothing after it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Api {
   pub version: u32,
   pub context: usize,
   pub log:     unsafe extern "C" fn(context: usize, level: u32, text: *const u8, len: usize),
   pub hook: unsafe extern "C" fn(
      context: usize,
      target: *mut c_void,
      detour: *mut c_void,
      original: *mut *mut c_void,
   ) -> i32,
   pub unhook:  unsafe extern "C" fn(context: usize, target: *mut c_void) -> i32,
}

/// `reply(slot, bytes, len)` copies the bytes.
pub type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);

static API: RwLock<Option<Api>> = RwLock::new(None);
/// Counts loads and unloads, so a thread from an earlier load stops.
static LOAD: AtomicU32 = AtomicU32::new(0);
/// Which filters to leave out: noise removal, echo removal, the bass cut,
/// the automatic gain.
static OUT: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];
static WORKS: AtomicBool = AtomicBool::new(false);
/// Whether the tone is wanted, and whether it can be had.
static TONE: AtomicBool = AtomicBool::new(false);
static TONE_WORKS: AtomicBool = AtomicBool::new(false);
/// The tone of each voice being encoded, by its Opus encoder. More than one
/// only while Discord changes calls.
static VOICES: Mutex<Vec<(usize, Tone)>> = Mutex::new(Vec::new());
static SETTINGS: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static PROCESSOR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ENCODE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

#[link(name = "kernel32")]
unsafe extern "system" {
   fn GetModuleHandleW(name: *const u16) -> *const u8;
}

fn log(warn: bool, text: &str) {
   let Some(api) = *API.read().unwrap_or_else(PoisonError::into_inner) else {
      return;
   };
   // SAFETY: `log` reads `len` bytes of `text`, which outlives the call.
   unsafe { (api.log)(api.context, if warn { 1 } else { 2 }, text.as_ptr(), text.len()) };
}

/// Runs `f`, or gives `fallback` when it panics: a panic unwinding into
/// Discord's frames would end Discord.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
   std::panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// Offsets of the engine's functions.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
   pub settings:  usize,
   pub processor: usize,
   /// None when only this one is missing, as the filters work without it.
   pub encode:    Option<usize>,
}

impl Found {
   pub fn new(image: &Image) -> Option<Self> {
      // `if state.device == None { *out = 2; return }`.
      let settings = image
         .only(&pattern("48 83 BA ?? ?? 00 00 FE 75 ?? C7 01 02 00 00 00 48 81 C4 28 01 00 00"))
         .and_then(|at| image.function(at))?;
      // Its start, up to `if settings.devices == None`.
      let processor = image.only(&pattern(
         "41 57 41 56 56 57 55 53 48 81 EC C8 00 00 00 48 89 D7 48 89 CE 80 BA B6 00 00 00 02 0F 84",
      ))?;
      // `processor.cut = ..`, which shows where the flag is.
      image.only(&pattern("C6 46 6D 00 44 88 76 6C 41 80 FF 02 0F 93 46 70"))?;
      // `processor.echo = settings.echo` and `processor.noise = settings.noise`.
      image.only(&pattern("0F B6 8F EC 00 00 00 88 4E 70"))?;
      image.only(&pattern("0F B6 8F FA 00 00 00 88 4E 77"))?;
      // `opus.encode(samples, out)` of a call's encoder, whole up to the call.
      let encode = image.only(&pattern(
         "56 57 53 48 83 EC 40 48 89 D7 48 89 CE 0F 28 84 24 80 00 00 00 0F 11 44 24 20 48 8D 4C 24 30 E8",
      ));
      Some(Self { settings: settings.start, processor, encode })
   }
}

/// # Safety
///
/// `base` is a loaded copy of the engine that never unloads.
pub unsafe fn install_at(base: *const u8) {
   // SAFETY: forwarded.
   let Some(found) = unsafe { Image::new(base) }.and_then(|image| Found::new(&image)) else {
      log(true, "Discord's sound engine changed, so its filters stay as they are");
      return;
   };
   let Some(api) = *API.read().unwrap_or_else(PoisonError::into_inner) else {
      return;
   };
   let hook = |offset: usize, detour: usize, original: &'static AtomicPtr<c_void>| {
      let target = ptr::with_exposed_provenance_mut(base.expose_provenance() + offset);
      // SAFETY: each detour takes what the code found was read to take.
      unsafe { (api.hook)(api.context, target, ptr::with_exposed_provenance_mut(detour), original.as_ptr()) == 0 }
   };
   let works = hook(found.settings, settings as Fill as usize, &SETTINGS)
      && hook(found.processor, processor as Fill as usize, &PROCESSOR);
   WORKS.store(works, Ordering::Release);
   log(!works, if works { "ready" } else { "could not hook Discord's sound engine" });
   let works = found.encode.is_some_and(|at| hook(at, encode as Encode as usize, &ENCODE));
   TONE_WORKS.store(works, Ordering::Release);
   if !works {
      log(true, "Discord's voice encoder changed, so the tone is not available");
   }
}

/// Fills the first from the second.
type Fill = unsafe extern "system" fn(*mut u8, *mut u8) -> usize;

/// Fills `out` with the user's settings, or 2 for none.
unsafe extern "system" fn settings(out: *mut u8, state: *mut u8) -> usize {
   // SAFETY: the engine's own arguments, and the hook filled `SETTINGS` first.
   let result = unsafe { std::mem::transmute::<*mut c_void, Fill>(SETTINGS.load(Ordering::Acquire))(out, state) };
   // SAFETY: settings are 0x100 bytes when they don't start with 2.
   unsafe {
      if out.cast::<u32>().read_unaligned() != 2 {
         if OUT[0].load(Ordering::Acquire) {
            out.add(NOISE).write(0xFF);
         }
         if OUT[1].load(Ordering::Acquire) {
            out.add(ECHO).write(0);
         }
         if OUT[3].load(Ordering::Acquire) {
            out.add(GAIN).write(0);
         }
      }
   }
   result
}

/// Fills `out` with what the sound processor is built from.
unsafe extern "system" fn processor(out: *mut u8, settings: *mut u8) -> usize {
   // SAFETY: as in `settings`.
   let result = unsafe { std::mem::transmute::<*mut c_void, Fill>(PROCESSOR.load(Ordering::Acquire))(out, settings) };
   if OUT[2].load(Ordering::Acquire) {
      // SAFETY: the original always writes this byte.
      unsafe { out.add(CUT).write(0) };
   }
   result
}

type Encode = unsafe extern "system" fn(*mut u8, *mut u8, *const f32, usize, *mut u8, usize) -> usize;

/// In the encoder: Opus's own state, 4 for 48 kHz, and 0 for one channel.
const OPUS: usize = 0x28;
const HERTZ: usize = 0x31;
const STEREO: usize = 0x32;

/// Encodes `len` samples, from -1 to 1, into `packet`. Two channels are a stream's sound, not
/// a voice.
unsafe extern "system" fn encode(
   out: *mut u8,
   encoder: *mut u8,
   samples: *const f32,
   len: usize,
   packet: *mut u8,
   room: usize,
) -> usize {
   // SAFETY: the hook filled `ENCODE` first.
   let original = unsafe { std::mem::transmute::<*mut c_void, Encode>(ENCODE.load(Ordering::Acquire)) };
   thread_local! {
      static TONED: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
   }
   let toned = guard(None, || {
      let on = TONE.load(Ordering::Acquire);
      // SAFETY: the engine's own encoder, checked before `samples` is read.
      let (opus, hertz, stereo) =
         unsafe { (encoder.add(OPUS).cast::<usize>().read_unaligned(), encoder.add(HERTZ).read(), encoder.add(STEREO).read()) };
      if hertz != 4 || stereo != 0 || samples.is_null() || len > 5760 {
         return None;
      }
      let mut voices = VOICES.lock().unwrap_or_else(PoisonError::into_inner);
      let at = voices.iter().position(|(of, _)| *of == opus);
      let at = match at {
         Some(at) => at,
         None if !on => return None,
         None => {
            if voices.len() == 4 {
               voices.remove(0);
            }
            voices.push((opus, Tone::default()));
            voices.len() - 1
         },
      };
      // SAFETY: the engine passes `len` samples.
      let from = unsafe { std::slice::from_raw_parts(samples, len) };
      let mut to = TONED.take();
      if voices[at].1.run(on, from, &mut to) {
         return Some(to);
      }
      voices.remove(at);
      TONED.set(to);
      None
   });
   let samples = toned.as_ref().map_or(samples, |toned| toned.as_ptr());
   // SAFETY: the engine's own arguments, or as many samples of ours.
   let result = unsafe { original(out, encoder, samples, len, packet, room) };
   if let Some(toned) = toned {
      guard((), || TONED.set(toned));
   }
   result
}

/// # Safety
///
/// high passes its live API.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
   guard(-1, || {
      // SAFETY: as above.
      let Some(api) = (unsafe { api.as_ref() }).copied().filter(|api| api.version == ABI_VERSION) else {
         return -1;
      };
      *API.write().unwrap_or_else(PoisonError::into_inner) = Some(api);
      let load = LOAD.fetch_add(1, Ordering::AcqRel) + 1;
      // The engine may load after plugins start.
      std::thread::spawn(move || {
         let name: Vec<u16> = ENGINE.encode_utf16().chain([0]).collect();
         while LOAD.load(Ordering::Acquire) == load {
            // SAFETY: `name` ends in a zero.
            let base = unsafe { GetModuleHandleW(name.as_ptr()) };
            if !base.is_null() {
               // SAFETY: Discord never unloads its engine.
               guard((), || unsafe { install_at(base) });
               return;
            }
            std::thread::sleep(Duration::from_millis(500));
         }
      });
      0
   })
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
   guard((), || {
      LOAD.fetch_add(1, Ordering::AcqRel);
      OUT.iter().for_each(|out| out.store(false, Ordering::Release));
      WORKS.store(false, Ordering::Release);
      TONE.store(false, Ordering::Release);
      TONE_WORKS.store(false, Ordering::Release);
      *API.write().unwrap_or_else(PoisonError::into_inner) = None;
   });
}

/// Takes five digits, 1 to leave a filter out: noise removal, echo removal,
/// the bass cut, the automatic gain. The last is 1 to switch the tone on. Replies two, 1 once the
/// filters and the tone can be had on this Discord build.
///
/// # Safety
///
/// `arg` holds `len` bytes, and `reply` takes `slot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filters(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
   guard((), || {
      if !arg.is_null() && len == OUT.len() + 1 {
         // SAFETY: as above.
         let arg = unsafe { std::slice::from_raw_parts(arg, len) };
         OUT.iter().zip(arg).for_each(|(out, digit)| out.store(*digit == b'1', Ordering::Release));
         TONE.store(arg[OUT.len()] == b'1', Ordering::Release);
      }
      let works = [&WORKS, &TONE_WORKS].map(|works| b'0' + u8::from(works.load(Ordering::Acquire)));
      // SAFETY: as above.
      unsafe { reply(slot, works.as_ptr(), works.len()) };
   });
}
