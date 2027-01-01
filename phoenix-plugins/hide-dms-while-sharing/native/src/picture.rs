//! A blurred picture of a chat window. It is made up, so nothing private can
//! be read back out of it.

/// Window pixels per picture pixel.
pub const SCALE: usize = 4;
const COARSE: usize = 8;

type Rgb = [f32; 3];

const RAIL: Rgb = [18.0, 18.0, 20.0];
const LIST: Rgb = [27.0, 27.0, 31.0];
const CHAT: Rgb = [37.0, 37.0, 42.0];
const TEXT: Rgb = [150.0, 152.0, 160.0];
const NAME: Rgb = [205.0, 206.0, 212.0];
const FACES: [Rgb; 5] =
   [[88.0, 101.0, 242.0], [59.0, 165.0, 93.0], [237.0, 66.0, 69.0], [250.0, 166.0, 26.0], [145.0, 100.0, 220.0]];

struct Canvas {
   wide:   usize,
   high:   usize,
   pixels: Vec<Rgb>,
}

impl Canvas {
   /// Fills window pixels from `x`, `y`.
   fn fill(&mut self, x: usize, y: usize, wide: usize, high: usize, color: Rgb) {
      for row in y / COARSE..((y + high) / COARSE).min(self.high) {
         for column in x / COARSE..((x + wide) / COARSE).min(self.wide) {
            self.pixels[row * self.wide + column] = color;
         }
      }
   }

   /// A box blur along rows or columns, which three times over looks smooth.
   fn blur(&mut self, along_rows: bool) {
      const REACH: usize = 2;
      let (length, lines) = if along_rows { (self.wide, self.high) } else { (self.high, self.wide) };
      let index = |line: usize, at: usize| if along_rows { line * self.wide + at } else { at * self.wide + line };
      let old = self.pixels.clone();
      for line in 0..lines {
         for at in 0..length {
            let mut sum = [0.0; 3];
            for near in at..=at + 2 * REACH {
               let near = near.saturating_sub(REACH).min(length - 1);
               for (sum, part) in sum.iter_mut().zip(old[index(line, near)]) {
                  *sum += part;
               }
            }
            self.pixels[index(line, at)] = sum.map(|part| part / (2 * REACH + 1) as f32);
         }
      }
   }
}

/// The picture for a window of `wide` by `high` pixels: its own width and
/// height, and its pixels as BGRX rows from the top.
#[must_use]
pub fn draw(wide: usize, high: usize) -> (usize, usize, Vec<u8>) {
   let mut canvas = Canvas { wide: wide.div_ceil(COARSE).max(1), high: high.div_ceil(COARSE).max(1), pixels: Vec::new() };
   canvas.pixels = vec![CHAT; canvas.wide * canvas.high];
   canvas.fill(0, 0, 72, high, RAIL);
   canvas.fill(72, 0, 300, high, LIST);
   for (at, y) in (40..high).step_by(56).enumerate() {
      canvas.fill(16, y, 40, 40, FACES[at * 3 % 5]);
      canvas.fill(88, y, 32, 32, FACES[(at * 2 + 1) % 5]);
      canvas.fill(136, y + 8, 90 + at * 53 % 110, 16, TEXT);
   }
   for (at, y) in (72..high.saturating_sub(110)).step_by(88).enumerate() {
      canvas.fill(396, y, 40, 40, FACES[at * 2 % 5]);
      canvas.fill(456, y, 80 + at * 37 % 70, 16, NAME);
      let room = wide.saturating_sub(520);
      canvas.fill(456, y + 24, (180 + at * 173 % 520).min(room), 16, TEXT);
      if at % 3 != 1 {
         canvas.fill(456, y + 48, (120 + at * 97 % 300).min(room), 16, TEXT);
      }
   }
   canvas.fill(392, high.saturating_sub(72), wide.saturating_sub(412), 48, [52.0, 52.0, 58.0]);
   for _ in 0..3 {
      canvas.blur(true);
      canvas.blur(false);
   }

   let (out_wide, out_high) = (wide.div_ceil(SCALE).max(1), high.div_ceil(SCALE).max(1));
   let mut out = Vec::with_capacity(out_wide * out_high * 4);
   // Between coarse pixels, smoothly.
   let place = |at: usize, length: usize| {
      let exact = ((at as f32 + 0.5) * SCALE as f32 / COARSE as f32 - 0.5).clamp(0.0, (length - 1) as f32);
      (exact as usize, (exact as usize + 1).min(length - 1), exact.fract())
   };
   for y in 0..out_high {
      let (top, bottom, down) = place(y, canvas.high);
      for x in 0..out_wide {
         let (left, right, along) = place(x, canvas.wide);
         let at = |row: usize, column: usize, part: usize| canvas.pixels[row * canvas.wide + column][part];
         for part in [2, 1, 0] {
            let above = at(top, left, part) * (1.0 - along) + at(top, right, part) * along;
            let below = at(bottom, left, part) * (1.0 - along) + at(bottom, right, part) * along;
            out.push((above * (1.0 - down) + below * down) as u8);
         }
         out.push(255);
      }
   }
   (out_wide, out_high, out)
}
