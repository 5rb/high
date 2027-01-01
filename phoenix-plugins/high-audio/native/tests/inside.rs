//! Hooks Discord's real engine file and asks its own code what it would do. Set
//! DISCORD_ENGINE to its path. Nothing here opens a sound device.

use std::{
   ffi::c_void,
   mem::transmute,
   ptr::{self, NonNull},
   sync::{Mutex, atomic::AtomicPtr},
};

use high_audio_native::{Api, Found, image::{Image, pattern}, install_at, filters, tone::Tone, sunbird_native_init, sunbird_native_unload};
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

fn ask(digits: &str) -> String {
   let mut out = String::new();
   unsafe { filters(digits.as_ptr(), digits.len(), reply, (&raw mut out).cast()) };
   out
}

type Fill = unsafe extern "system" fn(*mut u8, *mut u8) -> usize;

/// The settings the engine takes from its state, and what the processor gets.
fn run(settings: Fill, processor: Fill, devices: bool) -> ([u8; 0x100], [u8; 0x7C]) {
   let (mut out, mut state) = ([0_u8; 0x400], vec![0_u8; 0x3000]);
   // Everything on, with no device having a say, or one that has none.
   state[0x1450 + 0xEC] = 1;
   state[0x1450 + 0xED] = 1;
   state[0x1450 + 0xFA] = 2;
   state[0x1588] = 2;
   state[0x18F8..0x18FC].copy_from_slice(&(-2_i32).to_le_bytes());
   unsafe { settings(out.as_mut_ptr(), state.as_mut_ptr()) };
   let mut made = [0xAA_u8; 0x200];
   let mut wanted = out;
   wanted[0xB6] = if devices { 0 } else { 2 };
   unsafe { processor(made.as_mut_ptr(), wanted.as_mut_ptr()) };
   (out[..0x100].try_into().unwrap(), made[..0x7C].try_into().unwrap())
}

type Create = unsafe extern "system" fn(*mut u8, u32, u32, *const u8) -> *mut u8;
type Encode = unsafe extern "system" fn(*mut u8, *mut u8, *const f32, usize, *mut u8, usize) -> usize;

/// Two seconds of a buzz with a word's rhythm.
fn speech() -> Vec<f32> {
   (0..96_000)
      .map(|i| {
         let t = f64::from(i) / 48_000.0;
         let sum: f64 = (1..60).map(|n| (t * 130.0 * f64::from(n) * std::f64::consts::TAU).sin() / f64::from(n)).sum();
         (sum * 0.2 * (t * 9.0).sin().max(0.0)) as f32
      })
      .collect()
}

/// What the engine's own encoder makes of `sound`, 20 ms at a time.
fn packets(create: Create, encode: Encode, stereo: u32, sound: &[f32]) -> Vec<Vec<u8>> {
   #[repr(C, align(16))]
   struct Encoder([u8; 64]);
   let config: [u8; 10] = [9, 0, 0, 0, 0, 0, 0, 0, 1, 0];
   let mut encoder = Encoder([0; 64]);
   unsafe { create(encoder.0.as_mut_ptr(), 120, stereo, config.as_ptr()) };
   assert_eq!((encoder.0[0x31], u32::from(encoder.0[0x32])), (4, stereo));
   sound
      .chunks(960 << stereo)
      .map(|frame| {
         let (mut out, mut packet) = ([0_u32; 16], vec![0_u8; 1500]);
         unsafe { encode(out.as_mut_ptr().cast(), encoder.0.as_mut_ptr(), frame.as_ptr(), frame.len(), packet.as_mut_ptr(), 1500) };
         assert_eq!(out[0], 0, "the encoder refused: {out:?}");
         // Past its length the engine leaves scraps. 0 is a frame it skips.
         packet.truncate(out[2] as usize);
         packet
      })
      .collect()
}

#[test]
fn leaves_out_the_filters_and_nothing_else() {
   let Ok(path) = std::env::var("DISCORD_ENGINE") else {
      println!("DISCORD_ENGINE is not set, so nothing is checked");
      return;
   };
   let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
   let base = unsafe { LoadLibraryExW(path.as_ptr(), ptr::null_mut(), 8) };
   assert!(!base.is_null(), "the engine did not load: {}", std::io::Error::last_os_error());
   let found = Found::new(&unsafe { Image::new(base) }.unwrap()).expect("the engine's functions");
   println!("{found:x?}");
   let settings: Fill = unsafe { transmute(base.add(found.settings)) };
   let processor: Fill = unsafe { transmute(base.add(found.processor)) };
   let encode: Encode = unsafe { transmute(base.add(found.encode.expect("the encoder"))) };
   // `encoder.set_bitrate(64_000)`, in the function that creates one.
   let image = unsafe { Image::new(base) }.unwrap();
   let at = image.only(&pattern("41 B8 02 00 00 00 41 B9 00 FA 00 00 E8")).expect("the encoder's maker");
   let create: Create = unsafe { transmute(base.add(image.function(at).unwrap().start)) };
   let voice = speech();
   let plain = packets(create, encode, 0, &voice);
   assert!(plain.iter().filter(|packet| packet.len() > 40).count() > 30, "too little was encoded");
   println!("at: encoded");
   let stream = packets(create, encode, 1, &voice);
   let both = || [false, true].map(|devices| run(settings, processor, devices));
   let before = both();

   let api = Api { version: 1, context: 0, log, hook, unhook };
   assert_eq!(unsafe { sunbird_native_init(&api) }, 0);
   for _ in 0..100 {
      if ask("") == "11" {
         break;
      }
      std::thread::sleep(std::time::Duration::from_millis(50));
   }
   assert_eq!(ask("00000"), "11");
   let _ = install_at;
   assert!(both() == before, "it changes something with every switch off");

   // Which bytes differ from Discord's own, in the settings and the processor's.
   let changed = |digits: &str| {
      ask(digits);
      let mut places = std::collections::BTreeSet::new();
      for ((settings, processor), (settings_were, processor_were)) in both().iter().zip(&before) {
         places.extend((0..0x100).filter(|&i| settings[i] != settings_were[i]).map(|i| ("settings", i)));
         places.extend((0..0x7C).filter(|&i| processor[i] != processor_were[i]).map(|i| ("processor", i)));
      }
      places.into_iter().collect::<Vec<_>>()
   };
   assert_eq!(changed("10000"), [("processor", 0x77), ("settings", 0xFA)]);
   assert_eq!(changed("01000"), [("processor", 0x6E), ("processor", 0x70), ("settings", 0xEC)]);
   assert_eq!(changed("00100"), [("processor", 0x6C)]);
   let gain = changed("00010");
   println!("the gain is at {gain:x?}");
   assert!(gain.contains(&("settings", 0xED)) && gain.iter().filter(|(of, _)| *of == "settings").count() == 1);
   assert_eq!(changed("00001"), [], "the tone touches a filter");
   ask("11100");
   for (settings, processor) in both() {
      assert_eq!((settings[0xFA], settings[0xEC]), (0xFF, 0));
      assert_eq!((processor[0x77], processor[0x70], processor[0x6C]), (0xFF, 0, 0));
      // Discord's gain stays on unless asked.
      assert_eq!(settings[0xED], 1);
   }

   println!("at: filters checked");
   // Off, not a byte of a packet differs. On, Discord encodes the toned voice.
   assert!(packets(create, encode, 0, &voice) == plain);
   let mut tone = Tone::default();
   let mut toned = Vec::new();
   for frame in voice.chunks(960) {
      let mut to = Vec::new();
      assert!(tone.run(true, frame, &mut to));
      toned.extend(to);
   }
   let wanted = packets(create, encode, 0, &toned);
   assert!(wanted != plain);
   println!("at: tone on");
   ask("00001");
   assert!(packets(create, encode, 0, &voice) == wanted);
   assert!(packets(create, encode, 1, &voice) == stream, "a stream's sound is left alone");
   println!("at: tone checked");
   ask("00000");

   sunbird_native_unload();
   assert!(both() == before);
   for hook in HOOKS.lock().unwrap().drain(..) {
      unsafe { hook.detach() }.unwrap();
   }
}
