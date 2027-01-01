//! Hooks Discord's real engine file and encodes with its own encoder. Set
//! DISCORD_ENGINE to its path. Nothing here opens a sound device.

use std::{
   ffi::c_void,
   mem::transmute,
   ptr::{self, NonNull},
   sync::{Mutex, atomic::AtomicPtr},
};

use better_microphone_native::{Api, Found, image::Image, install_at, quality, sunbird_native_init, sunbird_native_unload};
use phoenix_hook::{Hook as _, Inline};

#[link(name = "kernel32")]
unsafe extern "system" {
   fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *const u8;
}

static HOOKS: Mutex<Vec<Inline>> = Mutex::new(Vec::new());

unsafe extern "C" fn log(_: usize, level: u32, text: *const u8, len: usize) {
   println!("[{level}] {}", String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, len) }));
}

unsafe extern "C" fn hook(_: usize, target: *mut c_void, detour: *mut c_void, original: *mut *mut c_void) -> i32 {
   let hooked = unsafe {
      Inline::attach_into(NonNull::new(target).unwrap(), NonNull::new(detour).unwrap(), &*original.cast::<AtomicPtr<c_void>>())
   };
   match hooked {
      Ok(hook) => {
         HOOKS.lock().unwrap().push(hook);
         0
      },
      Err(err) => {
         println!("{err}");
         -1
      },
   }
}

unsafe extern "C" fn unhook(_: usize, _: *mut c_void) -> i32 {
   -1
}

unsafe extern "C" fn reply(slot: *mut c_void, bytes: *const u8, len: usize) {
   unsafe { *slot.cast::<String>() = String::from_utf8_lossy(std::slice::from_raw_parts(bytes, len)).into_owned() };
}

fn ask(kilobits: &str) -> String {
   let mut out = String::new();
   unsafe { quality(kilobits.as_ptr(), kilobits.len(), reply, (&raw mut out).cast()) };
   out
}

#[repr(C, align(16))]
struct Encoder([u8; 64]);

#[test]
fn raises_the_real_encoder_and_nothing_else() {
   let Ok(path) = std::env::var("DISCORD_ENGINE") else {
      println!("DISCORD_ENGINE is not set, so nothing is checked");
      return;
   };
   let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
   let base = unsafe { LoadLibraryExW(path.as_ptr(), ptr::null_mut(), 8) };
   assert!(!base.is_null(), "the engine did not load: {}", std::io::Error::last_os_error());
   let found = Found::new(&unsafe { Image::new(base) }.unwrap()).expect("the encoder's functions");
   println!("{found:x?}");
   let create: unsafe extern "system" fn(*mut u8, u32, u32, *const u8) -> *mut u8 = unsafe { transmute(base.add(found.create)) };
   let set: unsafe extern "system" fn(*mut u8, u32) = unsafe { transmute(base.add(found.set)) };
   // Opus's own function, three calls down from the engine's.
   let encode: unsafe extern "C" fn(*mut c_void, *const f32, i32, *mut u8, i32) -> i32 =
      unsafe { transmute(base.add(usize::from_str_radix(&std::env::var("OPUS_ENCODE").unwrap(), 16).unwrap())) };

   // Discord's settings for a voice, as its own code passes them.
   let config: [u8; 10] = [9, 0, 0, 0, 0, 0, 0, 0, 1, 0];
   let new = || {
      let mut encoder = Encoder([0; 64]);
      unsafe { create(encoder.0.as_mut_ptr(), 120, 0, config.as_ptr()) };
      assert_ne!(encoder.0[0x3D], 2, "no encoder");
      encoder
   };
   // Kilobits per second of a rich sound, in 20 ms packets.
   let rate = |encoder: &mut Encoder| {
      let state = usize::from_ne_bytes(encoder.0[0x28..0x30].try_into().unwrap());
      let mut seed = 1_u32;
      let (mut bytes, mut packet) = (0, [0_u8; 1500]);
      for frame in 0..150 {
         let sound: Vec<f32> = (0..960)
            .map(|i| {
               seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
               let t = f64::from(frame * 960 + i) / 48_000.0;
               let tones: f64 = [220.0, 443.0, 1310.0, 3700.0, 9100.0].iter().map(|hz| (hz * t * std::f64::consts::TAU).sin()).sum();
               (tones * 0.076) as f32 + (seed >> 21) as f32 / 32_768.0
            })
            .collect();
         let size = unsafe { encode(ptr::with_exposed_provenance_mut(state), sound.as_ptr(), 960, packet.as_mut_ptr(), 1500) };
         assert!(size > 0, "Opus said {size}");
         bytes += size;
      }
      f64::from(bytes) * 8.0 / 3000.0
   };

   let before = rate(&mut new());
   let api = Api { version: 1, context: 0, log, hook, unhook };
   assert_eq!(unsafe { sunbird_native_init(&api) }, 0);
   // The library's own thread finds the engine too, by the same name.
   for _ in 0..100 {
      if ask("") == "1" {
         break;
      }
      std::thread::sleep(std::time::Duration::from_millis(50));
   }
   assert_eq!(ask(""), "1");
   let _ = install_at;

   let untouched = rate(&mut new());
   assert_eq!(ask("128"), "1");
   let better = rate(&mut new());
   ask("320");
   let best = rate(&mut new());
   let mut encoder = new();
   unsafe { set(encoder.0.as_mut_ptr(), 64_000) };
   let kept = rate(&mut encoder);
   unsafe { set(encoder.0.as_mut_ptr(), 24_000) };
   let poor_network = rate(&mut encoder);
   println!("before {before:.0}, untouched {untouched:.0}, 128: {better:.0}, 320: {best:.0}, kept {kept:.0}, poor network {poor_network:.0}");
   assert!((before - untouched).abs() < 0.5);
   assert!(better > before * 1.5 && best > better * 1.5);
   assert!(kept > better * 1.5 && poor_network < before);

   sunbird_native_unload();
   for hook in HOOKS.lock().unwrap().drain(..) {
      unsafe { hook.detach() }.unwrap();
   }
   assert!((rate(&mut new()) - before).abs() < 0.5);
}
