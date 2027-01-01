//! Finds functions in a loaded module by the code in them.

use std::{ops::Range, slice};

/// A module as it is loaded.
pub struct Image<'a> {
   code:      &'a [u8],
   /// Where `code` starts in the module.
   code_at:   usize,
   /// Start, end and unwind data of each function, in order.
   functions: Vec<[u32; 3]>,
   whole:     &'a [u8],
}

impl Image<'_> {
   /// # Safety
   ///
   /// `base` is a loaded module that never unloads.
   pub unsafe fn new(base: *const u8) -> Option<Self> {
      // SAFETY: as above, for every offset its headers give.
      let u32_at = |at: usize| unsafe { base.add(at).cast::<u32>().read_unaligned() };
      let u16_at = |at: usize| unsafe { base.add(at).cast::<u16>().read_unaligned() };
      let pe = u32_at(0x3C) as usize;
      if u16_at(0) != 0x5A4D || u32_at(pe) != 0x4550 || u16_at(pe + 24) != 0x20B {
         return None;
      }
      let size = u32_at(pe + 24 + 56) as usize;
      let sections = pe + 24 + usize::from(u16_at(pe + 20));
      let code = (0..usize::from(u16_at(pe + 6))).map(|i| sections + i * 40).find(|&at| u32_at(at + 36) & 0x20 != 0)?;
      let (code_len, code_at) = (u32_at(code + 8) as usize, u32_at(code + 12) as usize);
      // Entry 3 of the directory lists functions.
      let (table, bytes) = (u32_at(pe + 24 + 112 + 24) as usize, u32_at(pe + 24 + 112 + 28) as usize);
      if code_at + code_len > size || table + bytes > size {
         return None;
      }
      // SAFETY: both are inside the module.
      let (code, whole) = unsafe { (slice::from_raw_parts(base.add(code_at), code_len), slice::from_raw_parts(base, size)) };
      let functions = (0..bytes / 12).map(|i| [0, 4, 8].map(|field| u32_at(table + i * 12 + field))).collect();
      Some(Self { code, code_at, functions, whole })
   }

   /// The one place `pattern` matches, `None` standing for any byte.
   pub fn only(&self, pattern: &[Option<u8>]) -> Option<usize> {
      let fixed: Vec<_> = pattern.iter().enumerate().filter_map(|(i, byte)| byte.map(|byte| (i, byte))).collect();
      let mut places = self
         .code
         .windows(pattern.len())
         .enumerate()
         .filter(|(_, window)| fixed.iter().all(|&(i, byte)| window[i] == byte))
         .map(|(at, _)| at);
      let place = places.next()?;
      places.next().is_none().then_some(self.code_at + place)
   }

   /// The function holding `at`. Compilers split some, and later parts point to the first.
   pub fn function(&self, at: usize) -> Option<Range<usize>> {
      let next = self.functions.partition_point(|entry| entry[0] as usize <= at);
      let mut entry = *self.functions.get(next.checked_sub(1)?)?;
      if at >= entry[1] as usize {
         return None;
      }
      let end = entry[1] as usize;
      for _ in 0..8 {
         let info = entry[2] as usize;
         let head = self.whole.get(info..info + 4)?;
         if head[0] >> 3 & 4 == 0 {
            return Some(entry[0] as usize..end);
         }
         let parent = info + 4 + usize::from(head[2]).next_multiple_of(2) * 2;
         let parent = self.whole.get(parent..parent + 12)?;
         entry = [0, 4, 8].map(|field| u32::from_le_bytes(parent[field..field + 4].try_into().unwrap()));
      }
      None
   }
}

/// `41 ?? 03` as a pattern.
pub fn pattern(text: &str) -> Vec<Option<u8>> {
   text.split(' ').map(|byte| u8::from_str_radix(byte, 16).ok()).collect()
}

