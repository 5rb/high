//! The optional tone: a little warmer and clearer, and never louder. The
//! filters are Robert Bristow-Johnson's.

use std::f64::consts::PI;

const RATE: f64 = 48_000.0;

#[derive(Clone, Copy)]
enum Shape {
   HighPass,
   Bell(f64),
   HighShelf(f64),
}

/// Kind, hertz and Q: chest, less mud, words, air.
const CURVE: [(Shape, f64, f64); 4] = [
   (Shape::Bell(2.0), 160.0, 0.9),
   (Shape::Bell(-3.5), 420.0, 0.9),
   (Shape::Bell(4.0), 3_000.0, 0.7),
   (Shape::HighShelf(3.0), 8_500.0, 0.7),
];
/// How loud people hear a sound, after ITU-R BS.1770.
const HEARD: [(Shape, f64, f64); 2] = [(Shape::HighShelf(4.0), 1_500.0, 0.707), (Shape::HighPass, 38.0, 0.5)];

/// The loudest sample let out, just under full scale.
const CEILING: f32 = 0.977;
/// Quieter than this is no speech, as mean square.
const QUIET: f32 = 1e-6;

#[derive(Clone, Copy)]
struct Filter {
   b: [f32; 3],
   a: [f32; 2],
   z: [f32; 2],
}

impl Filter {
   fn new((shape, hz, q): (Shape, f64, f64)) -> Self {
      let (sin, cos) = (2.0 * PI * hz / RATE).sin_cos();
      let alpha = sin / (2.0 * q);
      let amp = |db: f64| 10_f64.powf(db / 40.0);
      let (b, a) = match shape {
         Shape::HighPass => {
            let b = f64::midpoint(1.0, cos);
            ([b, -2.0 * b, b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
         },
         Shape::Bell(db) => {
            let g = amp(db);
            ([1.0 + alpha * g, -2.0 * cos, 1.0 - alpha * g], [1.0 + alpha / g, -2.0 * cos, 1.0 - alpha / g])
         },
         Shape::HighShelf(db) => {
            let g = amp(db);
            let (up, down, root) = (g + 1.0, g - 1.0, 2.0 * g.sqrt() * alpha);
            (
               [g * (up + down * cos + root), -2.0 * g * (down + up * cos), g * (up + down * cos - root)],
               [up - down * cos + root, 2.0 * (down - up * cos), up - down * cos - root],
            )
         },
      };
      Self { b: b.map(|v| (v / a[0]) as f32), a: [(a[1] / a[0]) as f32, (a[2] / a[0]) as f32], z: [0.0; 2] }
   }

   fn run(&mut self, x: f32) -> f32 {
      let y = self.b[0] * x + self.z[0];
      self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
      self.z[1] = self.b[2] * x - self.a[1] * y;
      y
   }
}

fn run(filters: &mut [Filter], x: f32) -> f32 {
   filters.iter_mut().fold(x, |x, filter| filter.run(x))
}

/// Bends what is over the ceiling instead of cutting it flat.
fn round_off(x: f32) -> f32 {
   let over = x.abs() - CEILING;
   if over <= 0.0 { x } else { (CEILING + 0.02 * (over / 0.02).tanh()).copysign(x) }
}

/// One voice.
pub struct Tone {
   curve: [Filter; CURVE.len()],
   /// Loudness before and after.
   heard: [[Filter; HEARD.len()]; 2],
   power: [f32; 2],
   /// What keeps it as loud as it came.
   level: f32,
   /// How much of it is mixed in, so switching makes no click.
   mix:   f32,
   work:  Vec<f32>,
}

impl Default for Tone {
   fn default() -> Self {
      let heard = HEARD.map(Filter::new);
      Self { curve: CURVE.map(Filter::new), heard: [heard; 2], power: [0.0; 2], level: 0.7, mix: 0.0, work: Vec::new() }
   }
}

impl Tone {
   /// Writes `from` with the tone to `to`. False once it is switched `on` no
   /// longer and faded out, with `to` left alone.
   pub fn run(&mut self, on: bool, from: &[f32], to: &mut Vec<f32>) -> bool {
      if from.is_empty() || !on && self.mix == 0.0 {
         return false;
      }
      self.work.clear();
      let mut power = [0.0_f32; 2];
      let mut peak = 0.0_f32;
      for &x in from {
         let y = run(&mut self.curve, x);
         power[0] += run(&mut self.heard[0], x).powi(2);
         power[1] += run(&mut self.heard[1], y).powi(2);
         peak = peak.max(y.abs());
         self.work.push(y);
      }
      let count = from.len() as f32;
      // Only speech counts, about the last second of it.
      if power[0] / count > QUIET {
         let new = if self.power[0] == 0.0 { 1.0 } else { (count / 48_000.0).min(1.0) };
         for (kept, power) in self.power.iter_mut().zip(power) {
            *kept += (power / count - *kept) * new;
         }
      }
      let mut level = self.level;
      if self.power[1] > 0.0 {
         level = (self.power[0] / self.power[1]).sqrt().clamp(0.4, 1.0);
      }
      level = level.min(CEILING / peak.max(0.1));
      let mix = if on { 1.0 } else { 0.0 };
      // A change is spread over 10 ms, or 2 when it holds back a peak.
      let held = level < self.level && peak * self.level > CEILING;
      let spread = count.min(if held { 96.0 } else { 480.0 });
      to.clear();
      for (i, (&x, &y)) in from.iter().zip(&self.work).enumerate() {
         let way = ((i + 1) as f32 / spread).min(1.0);
         let level = self.level + (level - self.level) * way;
         let mix = self.mix + (mix - self.mix) * way;
         to.push(round_off(x + (y * level - x) * mix));
      }
      self.level = level;
      self.mix = mix;
      for filter in self.curve.iter_mut().chain(self.heard.as_flattened_mut()) {
         // Too small to hear, and slow to compute.
         for z in &mut filter.z {
            if !z.is_finite() || z.abs() < 1e-12 {
               *z = 0.0;
            }
         }
      }
      true
   }
}
