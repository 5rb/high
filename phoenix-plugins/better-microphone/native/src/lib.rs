//! Raises the bitrate of the Opus encoder Discord sends your voice with, as
//! the Vencord plugin `BetterMicrophone` does. The sound that reaches the
//! encoder, its volume included, stays exactly as Discord made it.
//!
//! Both functions are found by the code in them. On a Discord build where
//! either is missing, nothing changes.

#![cfg(all(windows, target_arch = "x86_64"))]

pub mod image;

use std::{
   ffi::c_void,
   panic::AssertUnwindSafe,
   ptr,
   sync::{
      PoisonError, RwLock,
      atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering},
   },
   time::Duration,
};

use image::{Image, pattern};

const ABI_VERSION: u32 = 1;
const ENGINE: &str = "discord_media_core.dll";
/// What Discord starts every voice encoder at. Below it the network is
/// struggling, and Discord's own choice stands.
const USUAL: u32 = 64_000;
/// The most Opus takes for one voice that still fits a packet.
const MOST: u32 = 320_000;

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
/// Bits per second, or 0 to leave Discord's.
static WANTED: AtomicU32 = AtomicU32::new(0);
static WORKS: AtomicBool = AtomicBool::new(false);
static CREATE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SET: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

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

/// Offsets of the encoder's functions in the engine.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
   pub create: usize,
   pub set:    usize,
}

impl Found {
   pub fn new(image: &Image) -> Option<Self> {
      // `encoder.set_bitrate(64_000)`, in the function that creates one.
      let create = image.only(&pattern("41 B8 02 00 00 00 41 B9 00 FA 00 00 E8")).and_then(|at| image.function(at))?;
      // `if bitrate != 0 { opus.set_bitrate(min(bitrate, i32::MAX)) }`, whole.
      let set = image.only(&pattern(
         "48 83 EC 38 85 D2 74 27 48 89 C8 81 FA FF FF FF 7F 41 B9 FF FF FF 7F 44 0F 42 CA 48 8D 4C 24 28 48 89 C2 41 B8 02 00 00 00 E8",
      ))?;
      Some(Self { create: create.start, set })
   }
}

/// # Safety
///
/// `base` is a loaded copy of the engine that never unloads.
pub unsafe fn install_at(base: *const u8) {
   // SAFETY: forwarded.
   let Some(found) = unsafe { Image::new(base) }.and_then(|image| Found::new(&image)) else {
      log(true, "Discord's voice encoder changed, so its quality stays as it is");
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
   // The setter first: creating uses it.
   let works = hook(found.set, set as Set as usize, &SET) && hook(found.create, create as Create as usize, &CREATE);
   WORKS.store(works, Ordering::Release);
   log(!works, if works { "ready" } else { "could not hook Discord's voice encoder" });
}

type Set = unsafe extern "system" fn(*mut u8, u32);
type Create = unsafe extern "system" fn(*mut u8, u32, u32, *const u8) -> *mut u8;

unsafe extern "system" fn set(encoder: *mut u8, bitrate: u32) {
   let wanted = WANTED.load(Ordering::Acquire);
   let bitrate = if bitrate >= USUAL { bitrate.max(wanted) } else { bitrate };
   // SAFETY: the engine's own encoder, and the hook filled `SET` first.
   unsafe { std::mem::transmute::<*mut c_void, Set>(SET.load(Ordering::Acquire))(encoder, bitrate) }
}

/// Fills `out` with a new encoder, or an error, which has 2 at 0x3D.
unsafe extern "system" fn create(out: *mut u8, payload: u32, stereo: u32, config: *const u8) -> *mut u8 {
   // SAFETY: the engine's own arguments, and the hook filled `CREATE` first.
   let made = unsafe { std::mem::transmute::<*mut c_void, Create>(CREATE.load(Ordering::Acquire))(out, payload, stereo, config) };
   let wanted = WANTED.load(Ordering::Acquire);
   // SAFETY: the original filled `out`.
   unsafe {
      if wanted > USUAL && out.add(0x3D).read() != 2 {
         std::mem::transmute::<*mut c_void, Set>(SET.load(Ordering::Acquire))(out, wanted);
      }
   }
   made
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
      WANTED.store(0, Ordering::Release);
      WORKS.store(false, Ordering::Release);
      *API.write().unwrap_or_else(PoisonError::into_inner) = None;
   });
}

/// Takes kilobits per second as text, and replies `1` once the encoder is
/// reached on this Discord build, else `0`.
///
/// # Safety
///
/// `arg` holds `len` bytes, and `reply` takes `slot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn quality(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
   guard((), || {
      if !arg.is_null() && len > 0 {
         // SAFETY: as above.
         let arg = unsafe { std::slice::from_raw_parts(arg, len) };
         if let Some(kilobits) = std::str::from_utf8(arg).ok().and_then(|text| text.parse::<u32>().ok()) {
            WANTED.store(kilobits.saturating_mul(1000).min(MOST), Ordering::Release);
         }
      }
      let works = if WORKS.load(Ordering::Acquire) { "1" } else { "0" };
      // SAFETY: as above.
      unsafe { reply(slot, works.as_ptr(), 1) };
   });
}
