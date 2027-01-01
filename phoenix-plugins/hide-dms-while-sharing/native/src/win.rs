//! Discord's windows and the stand-ins behind them.

use std::{ffi::c_void, ptr, sync::{Once, OnceLock}};

use crate::picture;

pub type Hwnd = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Rect {
   left:   i32,
   top:    i32,
   right:  i32,
   bottom: i32,
}

#[repr(C)]
struct Class {
   size:       u32,
   style:      u32,
   procedure:  unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
   extra:      [i32; 2],
   instance:   *mut c_void,
   icon:       *mut c_void,
   cursor:     *mut c_void,
   background: *mut c_void,
   menu:       *const u16,
   name:       *const u16,
   small_icon: *mut c_void,
}

#[repr(C)]
struct Paint {
   context: *mut c_void,
   erase:   i32,
   area:    Rect,
   rest:    [i32; 10],
}

#[repr(C)]
struct Bitmap {
   size:     u32,
   wide:     i32,
   high:     i32,
   planes:   u16,
   bits:     u16,
   rest:     [u32; 6],
}

#[repr(C)]
struct Message([usize; 6]);

#[repr(C)]
struct ThreadInfo {
   size:    u32,
   flags:   u32,
   windows: [Hwnd; 6],
   caret:   Rect,
}

#[link(name = "user32")]
unsafe extern "system" {
   fn EnumWindows(each: unsafe extern "system" fn(Hwnd, isize) -> i32, arg: isize) -> i32;
   fn GetWindowThreadProcessId(window: Hwnd, process: *mut u32) -> u32;
   fn GetClassNameW(window: Hwnd, name: *mut u16, len: i32) -> i32;
   fn IsWindowVisible(window: Hwnd) -> i32;
   fn IsIconic(window: Hwnd) -> i32;
   fn IsZoomed(window: Hwnd) -> i32;
   fn GetWindow(window: Hwnd, which: u32) -> Hwnd;
   fn GetWindowLongW(window: Hwnd, which: i32) -> i32;
   fn GetGUIThreadInfo(thread: u32, info: *mut ThreadInfo) -> i32;
   fn GetWindowDisplayAffinity(window: Hwnd, affinity: *mut u32) -> i32;
   fn SetWindowDisplayAffinity(window: Hwnd, affinity: u32) -> i32;
   fn SetWindowPos(window: Hwnd, after: Hwnd, x: i32, y: i32, wide: i32, high: i32, flags: u32) -> i32;
   fn ShowWindow(window: Hwnd, how: i32) -> i32;
   fn DestroyWindow(window: Hwnd) -> i32;
   fn RegisterClassExW(class: *const Class) -> u16;
   #[allow(clippy::too_many_arguments)]
   fn CreateWindowExW(
      extended: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, wide: i32, high: i32,
      parent: Hwnd, menu: *mut c_void, instance: *mut c_void, arg: *mut c_void,
   ) -> Hwnd;
   fn DefWindowProcW(window: Hwnd, message: u32, first: usize, second: isize) -> isize;
   fn GetClientRect(window: Hwnd, area: *mut Rect) -> i32;
   fn InvalidateRect(window: Hwnd, area: *const Rect, erase: i32) -> i32;
   fn BeginPaint(window: Hwnd, paint: *mut Paint) -> *mut c_void;
   fn EndPaint(window: Hwnd, paint: *const Paint) -> i32;
   fn PeekMessageW(message: *mut Message, window: Hwnd, first: u32, last: u32, remove: u32) -> i32;
   fn DispatchMessageW(message: *const Message) -> isize;
   fn MsgWaitForMultipleObjects(count: u32, handles: *const *mut c_void, all: i32, ms: u32, wake: u32) -> u32;
   fn SetThreadDpiAwarenessContext(context: isize) -> isize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
   fn SetStretchBltMode(context: *mut c_void, mode: i32) -> i32;
   #[allow(clippy::too_many_arguments)]
   fn StretchDIBits(
      context: *mut c_void, x: i32, y: i32, wide: i32, high: i32, from_x: i32, from_y: i32, from_wide: i32,
      from_high: i32, bits: *const u8, info: *const Bitmap, usage: u32, operation: u32,
   ) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
   fn DwmGetWindowAttribute(window: Hwnd, which: u32, value: *mut c_void, size: u32) -> i32;
   fn DwmSetWindowAttribute(window: Hwnd, which: u32, value: *const c_void, size: u32) -> i32;
}

unsafe extern "system" {
   fn GetCurrentProcessId() -> u32;
   fn CreateEventW(security: *const c_void, manual: i32, set: i32, name: *const u16) -> *mut c_void;
   fn SetEvent(event: *mut c_void) -> i32;
   fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

const EXCLUDE: u32 = 0x11;
const TOP: Hwnd = ptr::without_provenance_mut(usize::MAX);

/// GPUI's class, which every window Discord shows has.
const DISCORD: &str = "Zed::Window";
const STAND_IN: &str = "HighStandIn";

fn wide(text: &str) -> Vec<u16> {
   text.encode_utf16().chain([0]).collect()
}

unsafe extern "system" fn collect(window: Hwnd, found: isize) -> i32 {
   // SAFETY: `found` is `windows`'s list, and the rest reads a live window.
   unsafe {
      let mut process = 0;
      GetWindowThreadProcessId(window, &raw mut process);
      if process == GetCurrentProcessId() && IsWindowVisible(window) != 0 {
         let mut name = [0_u16; 32];
         let len = GetClassNameW(window, name.as_mut_ptr(), 32);
         if String::from_utf16_lossy(&name[..usize::try_from(len).unwrap_or(0)]) == DISCORD {
            (*ptr::with_exposed_provenance_mut::<Vec<Hwnd>>(found.cast_unsigned())).push(window);
         }
      }
   }
   1
}

fn windows() -> Vec<Hwnd> {
   let mut found = Vec::<Hwnd>::new();
   // SAFETY: the list outlives the call.
   unsafe { EnumWindows(collect, (&raw mut found).expose_provenance().cast_signed()) };
   found
}

/// Takes Discord's windows out of captures, or puts them back. False when
/// Windows refuses one.
pub fn exclude(on: bool) -> bool {
   let wanted = if on { EXCLUDE } else { 0 };
   windows().into_iter().fold(true, |fine, window| {
      let mut now = 0;
      // SAFETY: a window of this process.
      unsafe {
         GetWindowDisplayAffinity(window, &raw mut now);
         fine & (now == wanted || SetWindowDisplayAffinity(window, wanted) != 0)
      }
   })
}

unsafe extern "system" fn procedure(window: Hwnd, message: u32, first: usize, second: isize) -> isize {
   const WM_PAINT: u32 = 0x0F;
   const WM_ERASEBKGND: u32 = 0x14;
   // SAFETY: Windows calls this for stand-ins only.
   unsafe {
      match message {
         WM_PAINT => {
            let mut paint = Paint { context: ptr::null_mut(), erase: 0, area: Rect::default(), rest: [0; 10] };
            let context = BeginPaint(window, &raw mut paint);
            let mut area = Rect::default();
            GetClientRect(window, &raw mut area);
            if area.right > 0 && area.bottom > 0 {
               let (across, down, pixels) =
                  picture::draw(area.right.unsigned_abs() as usize, area.bottom.unsigned_abs() as usize);
               let (across, down) = (across as i32, down as i32);
               // Rows from the top.
               let info = Bitmap { size: 40, wide: across, high: -down, planes: 1, bits: 32, rest: [0; 6] };
               SetStretchBltMode(context, 3);
               let scale = picture::SCALE as i32;
               StretchDIBits(
                  context, 0, 0, across * scale, down * scale, 0, 0, across, down, pixels.as_ptr(), &raw const info,
                  0, 0x00CC_0020,
               );
            }
            EndPaint(window, &raw const paint);
            0
         },
         WM_ERASEBKGND => 1,
         _ => DefWindowProcW(window, message, first, second),
      }
   }
}

/// Whether `window` is kept on top.
fn on_top(window: Hwnd) -> bool {
   // SAFETY: reads a window's style, or fails with 0.
   unsafe { GetWindowLongW(window, -20) & 8 != 0 }
}

/// A stand-in, for good in the layer of windows kept `top` or not: Windows
/// doesn't always let one in later.
fn make(top: bool) -> Hwnd {
   static CLASS: Once = Once::new();
   let name = wide(STAND_IN);
   // SAFETY: plain window creation. The class name outlives the call, and
   // Windows copies it.
   unsafe {
      let instance = GetModuleHandleW(ptr::null());
      CLASS.call_once(|| {
         RegisterClassExW(&Class {
            size: size_of::<Class>() as u32,
            style: 0,
            procedure,
            extra: [0; 2],
            instance,
            icon: ptr::null_mut(),
            cursor: ptr::null_mut(),
            background: ptr::null_mut(),
            menu: ptr::null(),
            name: name.as_ptr(),
            small_icon: ptr::null_mut(),
         });
      });
      // A popup that never takes focus or a place in the taskbar.
      CreateWindowExW(
         0x0800_0080 | if top { 8 } else { 0 }, name.as_ptr(), ptr::null(), 0x8000_0000, 0, 0, 1, 1, ptr::null_mut(), ptr::null_mut(), instance,
         ptr::null_mut(),
      )
   }
}

struct StandIn {
   discord: Hwnd,
   window:  Hwnd,
   area:    Rect,
   top:     bool,
   shown:   bool,
}

impl StandIn {
   fn hide(&mut self) {
      if std::mem::take(&mut self.shown) {
         // SAFETY: this thread's own window.
         unsafe { ShowWindow(self.window, 0) };
      }
   }

   fn follow(&mut self, hidden: bool) {
      // SAFETY: reads Discord's window, which may be gone, and moves our own.
      unsafe {
         let (mut area, mut cloaked) = (Rect::default(), 0_u32);
         let known = DwmGetWindowAttribute(self.discord, 9, (&raw mut area).cast(), 16) == 0;
         // On another virtual desktop.
         DwmGetWindowAttribute(self.discord, 14, (&raw mut cloaked).cast(), 4);
         let mut info = ThreadInfo {
            size: size_of::<ThreadInfo>() as u32,
            flags: 0,
            windows: [ptr::null_mut(); 6],
            caret: Rect::default(),
         };
         GetGUIThreadInfo(GetWindowThreadProcessId(self.discord, ptr::null_mut()), &raw mut info);
         // While Discord is dragged about in full view, it would trail behind.
         let dragged = !hidden && info.flags & 2 != 0;
         if !known || cloaked != 0 || dragged || IsIconic(self.discord) != 0 {
            self.hide();
            return;
         }
         const NEXT: u32 = 2;
         let moved = area != self.area;
         if self.shown && !moved && GetWindow(self.discord, NEXT) == self.window {
            return;
         }
         if moved {
            // As round as Discord's own corners.
            let corners = if IsZoomed(self.discord) != 0 { 1_u32 } else { 2 };
            DwmSetWindowAttribute(self.window, 33, (&raw const corners).cast(), 4);
         }
         // No focus, shown, right behind Discord. In the layer of windows kept
         // on top, behind the last one means out of it, so there Discord goes
         // above instead.
         let order = if self.top { 0x0054 } else { 0x0050 };
         SetWindowPos(
            self.window, self.discord, area.left, area.top, area.right - area.left, area.bottom - area.top, order,
         );
         if self.top {
            SetWindowPos(self.discord, TOP, 0, 0, 0, 0, 0x4013);
         }
         if moved {
            InvalidateRect(self.window, ptr::null(), 0);
         }
         self.area = area;
         self.shown = true;
      }
   }
}

/// Belongs to one thread, like its windows.
pub struct StandIns(Vec<StandIn>);

impl StandIns {
   pub fn new() -> StandIns {
      // SAFETY: sets how this thread measures: in real pixels.
      unsafe { SetThreadDpiAwarenessContext(-4) };
      StandIns(Vec::new())
   }

   pub fn tick(&mut self, wanted: bool, hidden: bool) {
      let found = if wanted { windows() } else { Vec::new() };
      self.0.retain(|stand_in| {
         let stays = found.contains(&stand_in.discord) && on_top(stand_in.discord) == stand_in.top;
         if !stays {
            // SAFETY: this thread's own window.
            unsafe { DestroyWindow(stand_in.window) };
         }
         stays
      });
      for discord in found {
         if !self.0.iter().any(|stand_in| stand_in.discord == discord) {
            let top = on_top(discord);
            let window = make(top);
            if !window.is_null() {
               self.0.push(StandIn { discord, window, area: Rect::default(), top, shown: false });
            }
         }
      }
      for stand_in in &mut self.0 {
         stand_in.follow(hidden);
      }
   }
}

impl Drop for StandIns {
   fn drop(&mut self) {
      self.tick(false, false);
   }
}

/// Set to end [`wait`] early. Null when Windows has none to give, and then
/// waits just run out.
fn event() -> *mut c_void {
   static EVENT: OnceLock<usize> = OnceLock::new();
   // SAFETY: an unnamed event, kept for good.
   let event = EVENT.get_or_init(|| unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) }.expose_provenance());
   ptr::with_exposed_provenance_mut(*event)
}

pub fn wake() {
   // SAFETY: a live event, or null, which Windows refuses.
   unsafe { SetEvent(event()) };
}

/// Handles this thread's window messages for `ms`, or until [`wake`].
pub fn wait(ms: u32) {
   let event = event();
   // SAFETY: a plain message loop.
   unsafe {
      MsgWaitForMultipleObjects(u32::from(!event.is_null()), &raw const event, 0, ms, 0x04FF);
      let mut message = Message([0; 6]);
      while PeekMessageW(&raw mut message, ptr::null_mut(), 0, 0, 1) != 0 {
         DispatchMessageW(&raw const message);
      }
   }
}
