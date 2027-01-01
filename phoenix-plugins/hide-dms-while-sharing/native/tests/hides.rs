//! Shows a small red window for a moment and captures the screen as Windows
//! gives it to others. It has the class of Discord's window, in this process.

use std::{
   ffi::c_void, ptr,
   sync::{Mutex, atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering}},
   thread::sleep, time::Duration,
};

use hide_dms_while_sharing_native::{Api, DrawCallback, Reply, chats, open, picture, share, sunbird_native_init, sunbird_native_unload};

type Handle = *mut c_void;

#[link(name = "user32")]
unsafe extern "system" {
   fn RegisterClassW(class: *const [usize; 9]) -> u16;
   fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, a: Handle, b: Handle, c: Handle, d: Handle) -> Handle;
   fn DefWindowProcW(window: Handle, message: u32, first: usize, second: isize) -> isize;
   fn GetMessageW(message: *mut [usize; 6], window: Handle, first: u32, last: u32) -> i32;
   fn DispatchMessageW(message: *const [usize; 6]) -> isize;
   fn GetDC(window: Handle) -> Handle;
   fn ReleaseDC(window: Handle, context: Handle) -> i32;
   fn ShowWindowAsync(window: Handle, how: i32) -> i32;
   fn GetWindowDisplayAffinity(window: Handle, affinity: *mut u32) -> i32;
   fn SetWindowPos(window: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
   fn IsWindowVisible(window: Handle) -> i32;
   fn GetWindow(window: Handle, which: u32) -> Handle;
   fn GetWindowLongW(window: Handle, which: i32) -> i32;
   fn FindWindowExW(parent: Handle, after: Handle, class: *const u16, title: *const u16) -> Handle;
   fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
   fn CreateSolidBrush(color: u32) -> Handle;
   fn CreateCompatibleDC(context: Handle) -> Handle;
   fn CreateCompatibleBitmap(context: Handle, w: i32, h: i32) -> Handle;
   fn SelectObject(context: Handle, object: Handle) -> Handle;
   fn BitBlt(to: Handle, x: i32, y: i32, w: i32, h: i32, from: Handle, fx: i32, fy: i32, how: u32) -> i32;
   fn GetPixel(context: Handle, x: i32, y: i32) -> u32;
   fn DeleteDC(context: Handle) -> i32;
   fn DeleteObject(object: Handle) -> i32;
}

static CHANNEL: AtomicU64 = AtomicU64::new(0);
static DRAW: Mutex<Option<DrawCallback>> = Mutex::new(None);
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static ASKS: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" fn log(_: usize, _: u32, _: *const u8, _: usize) {}
unsafe extern "C" fn hook(_: usize, _: Handle, _: Handle, _: *mut Handle) -> i32 { -1 }
unsafe extern "C" fn unhook(_: usize, _: Handle) -> i32 { -1 }
unsafe extern "C" fn query(_: usize, what: *const u8, len: usize, reply: Reply, slot: Handle) -> i32 {
   ASKS.fetch_add(1, Ordering::Relaxed);
   if unsafe { std::slice::from_raw_parts(what, len) } != b"channel" { return -1; }
   let text = CHANNEL.load(Ordering::Relaxed).to_string();
   unsafe { reply(slot, text.as_ptr(), text.len()) };
   0
}
unsafe extern "C" fn observe(_: usize, callback: Option<DrawCallback>) -> i32 { *DRAW.lock().unwrap() = callback; 0 }

unsafe extern "C" fn gone(_: usize, _: *const u8, _: usize, _: Reply, _: Handle) -> i32 { std::process::abort() }
unsafe extern "C" fn gone_too(_: usize, _: Option<DrawCallback>) -> i32 { std::process::abort() }

static API: Api = Api { version: 1, context: 0, log, hook, unhook, query, observe_draw: observe };

unsafe extern "C" fn reply(slot: Handle, bytes: *const u8, len: usize) {
   unsafe { *slot.cast::<Vec<u8>>() = std::slice::from_raw_parts(bytes, len).to_vec() };
}
type Export = unsafe extern "C" fn(*const u8, usize, Reply, Handle);
fn call(export: Export, arg: &str) -> String {
   let mut out = Vec::<u8>::new();
   unsafe { export(arg.as_ptr(), arg.len(), reply, (&raw mut out).cast()) };
   String::from_utf8(out).unwrap()
}
/// Draws a frame showing `channel`, as high would.
fn frame(channel: u64) {
   CHANNEL.store(channel, Ordering::Relaxed);
   let draw = DRAW.lock().unwrap().expect("a draw callback");
   unsafe { draw(1, 1); draw(1, 0) };
}
fn utf16(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }

const X: i32 = 60;
const Y: i32 = 60;
const W: i32 = 640;
const H: i32 = 420;

/// Pixels of the window's place as a capture has them.
fn capture() -> Vec<u32> {
   unsafe {
      let screen = GetDC(ptr::null_mut());
      let (copy, bitmap) = (CreateCompatibleDC(screen), CreateCompatibleBitmap(screen, W, H));
      let old = SelectObject(copy, bitmap);
      assert_ne!(BitBlt(copy, 0, 0, W, H, screen, X, Y, 0x00CC_0020), 0);
      let pixels = (0..24).flat_map(|row| (0..32).map(move |column| (20 + column * 19, 20 + row * 16)))
         .map(|(x, y)| GetPixel(copy, x, y)).collect();
      SelectObject(copy, old);
      DeleteObject(bitmap);
      DeleteDC(copy);
      ReleaseDC(ptr::null_mut(), screen);
      pixels
   }
}
const RED: u32 = 0x0000_FF;
fn red() -> usize { capture().iter().filter(|&&pixel| pixel == RED).count() }
fn affinity() -> u32 {
   let mut now = 9;
   unsafe { GetWindowDisplayAffinity(ptr::with_exposed_provenance_mut(WINDOW.load(Ordering::Acquire)), &raw mut now) };
   now
}
fn pause(ms: u64) { sleep(Duration::from_millis(ms)); }
fn show(how: i32) { unsafe { ShowWindowAsync(ptr::with_exposed_provenance_mut(WINDOW.load(Ordering::Acquire)), how) }; pause(500); }
/// Moves the window over all others, to stay there or not.
fn layer(top: bool) {
   let after = ptr::without_provenance_mut(if top { usize::MAX } else { usize::MAX - 1 });
   unsafe { SetWindowPos(ptr::with_exposed_provenance_mut(WINDOW.load(Ordering::Acquire)), after, 0, 0, 0, 0, 0x0013) };
   pause(200);
}
/// This process's stand-in. A Discord that really shares has its own.
fn stand_in() -> Handle {
   let (name, mut found) = (utf16("HighStandIn"), ptr::null_mut());
   loop {
      let mut process = 0;
      unsafe {
         found = FindWindowExW(ptr::null_mut(), found, name.as_ptr(), ptr::null());
         GetWindowThreadProcessId(found, &raw mut process);
      }
      if found.is_null() || process == std::process::id() { return found; }
   }
}

/// The first window to be seen behind ours is the stand-in.
fn behind() {
   let mut next = ptr::with_exposed_provenance_mut(WINDOW.load(Ordering::Acquire));
   loop {
      next = unsafe { GetWindow(next, 2) };
      assert!(!next.is_null(), "no stand-in behind");
      if unsafe { IsWindowVisible(next) } != 0 { break; }
   }
   assert_eq!(next, stand_in());
}

/// `seen` is the stand-in, not whatever is behind.
fn replaced(seen: &[u32]) {
   let all = seen.len();
   let (wide, high, picture) = picture::draw(W as usize, H as usize);
   let near = seen.iter().enumerate().filter(|&(at, pixel)| {
      let (x, y) = (20 + at % 32 * 19, 20 + at / 32 * 16);
      let from = ((y / 4).min(high - 1) * wide + (x / 4).min(wide - 1)) * 4;
      let [red, green, blue, _] = pixel.to_le_bytes();
      [blue, green, red].iter().zip(&picture[from..]).all(|(a, b)| a.abs_diff(*b) < 12)
   }).count();
   let next = unsafe { GetWindow(ptr::with_exposed_provenance_mut(WINDOW.load(Ordering::Acquire)), 2) };
   let style = unsafe { GetWindowLongW(stand_in(), -20) };
   assert!(near > all * 95 / 100, "{near} of {all} from the stand-in {:?}, next {next:?}, style {style:x}", stand_in());
}

#[test]
fn captures_never_show_a_dm() {
   std::thread::spawn(|| unsafe {
      let name = utf16("Zed::Window");
      let class: [usize; 9] = [0, DefWindowProcW as *const () as usize, 0, 0, 0, 0, CreateSolidBrush(RED) as usize, 0, name.as_ptr() as usize];
      assert_ne!(RegisterClassW(&raw const class), 0);
      // Without taking focus.
      let window = CreateWindowExW(0x0800_0080, name.as_ptr(), ptr::null(), 0x9000_0000, X, Y, W, H, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
      WINDOW.store(window as usize, Ordering::Release);
      let mut message = [0; 6];
      while GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&raw const message); }
   });
   pause(400);
   // On top, so the windows of whoever uses this computer stay out of it.
   layer(true);
   let all = 24 * 32;
   assert_eq!(red(), all, "the window shows");

   // As high does it: the table is gone right after.
   let mut table = Box::new(API);
   assert_eq!(unsafe { sunbird_native_init(&raw const *table) }, 0);
   table.query = gone;
   table.observe_draw = gone_too;
   assert_eq!(call(chats, "70\n71"), "ok");
   CHANNEL.store(70, Ordering::Relaxed);
   assert!(DRAW.lock().unwrap().is_none());
   assert_eq!((affinity(), red()), (0, all), "a DM without sharing");

   // Starts with the DM already open.
   assert_eq!(call(share, "dms"), "ok");
   assert_eq!(affinity(), 0x11);
   pause(200);
   let seen = capture();
   assert!(!seen.contains(&RED), "the DM shows");
   replaced(&seen);
   // Discord is no such window, and there only the order can be told.
   layer(false);
   behind();
   layer(true);
   behind();
   replaced(&capture());

   frame(5);
   assert_eq!(affinity(), 0x11, "the DM may still be on screen");
   pause(700);
   assert_eq!((affinity(), red()), (0, all), "a server shows");

   // Hidden before the frame is out, and through a quick look at a server.
   frame(71);
   assert_eq!(affinity(), 0x11);
   frame(5);
   frame(71);
   pause(700);
   assert_eq!(affinity(), 0x11);
   assert_eq!(red(), 0);

   // The cache's word, for chats without a message box.
   call(open, "server");
   pause(700);
   assert_eq!(affinity(), 0);
   call(open, "dm");
   assert_eq!(affinity(), 0x11);

   assert_eq!(call(share, "all"), "ok");
   frame(5);
   pause(700);
   assert_eq!((affinity(), red()), (0x11, 0), "all of Discord");

   // Minimized, the stand-in goes too.
   assert!(!stand_in().is_null());
   show(7);
   let gone = capture();
   let same = gone.iter().zip(&seen).filter(|(a, b)| a == b).count();
   assert!(same < all / 2, "{same} left of the stand-in");
   show(4);
   assert_eq!(red(), 0);

   call(share, "off");
   assert!(DRAW.lock().unwrap().is_none(), "no work without sharing");
   pause(700);
   assert_eq!((affinity(), red()), (0, all));
   assert!(stand_in().is_null());

   // Turned off while hidden.
   call(share, "all");
   assert_eq!(affinity(), 0x11);
   sunbird_native_unload();
   assert_eq!(affinity(), 0);
   assert_eq!(call(share, "all"), "failed");
   pause(400);
   assert!(stand_in().is_null());
   assert_eq!(red(), all);
}

#[test]
fn draws_at_any_size() {
   for (wide, high) in [(1, 1), (3, 900), (500, 40), (2576, 1408)] {
      let (across, down, pixels) = picture::draw(wide, high);
      assert_eq!(pixels.len(), across * down * 4);
      if wide == 2576 && let Some(path) = std::env::var_os("PICTURE") {
         let mut out = format!("P6 {across} {down} 255\n").into_bytes();
         out.extend(pixels.chunks(4).flat_map(|p| [p[2], p[1], p[0]]));
         std::fs::write(path, out).unwrap();
      }
   }
}
