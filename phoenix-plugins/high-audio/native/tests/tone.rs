//! The tone on made-up sound, and on a recording: CLIP names a raw file of
//! 48 kHz mono i16, and the toned one is written beside it as `.toned`.

use high_audio_native::tone::Tone;

fn toned(sound: &[f32], on: impl Fn(usize) -> bool) -> Vec<f32> {
   let mut tone = Tone::default();
   let mut whole = Vec::new();
   for (i, frame) in sound.chunks(960).enumerate() {
      let mut to = Vec::new();
      if tone.run(on(i), frame, &mut to) { whole.extend(to) } else { whole.extend(frame) }
   }
   whole
}

fn sine(hz: f64, height: f64, seconds: u32) -> Vec<f32> {
   (0..48_000 * seconds).map(|i| ((f64::from(i) / 48_000.0 * hz * std::f64::consts::TAU).sin() * height) as f32).collect()
}

fn rms(sound: &[f32]) -> f64 {
   (sound.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / sound.len() as f64).sqrt()
}

#[test]
fn switches_without_a_click_and_leaves_no_trace() {
   let sound = sine(200.0, 0.25, 2);
   let out = toned(&sound, |i| (30..60).contains(&i));
   assert_eq!(out[..30 * 960], sound[..30 * 960]);
   assert_eq!(out[61 * 960..], sound[61 * 960..]);
   assert!(out[30 * 960..60 * 960] != sound[30 * 960..60 * 960]);
   let step = |sound: &[f32]| sound.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max);
   assert!(step(&out) <= step(&sound) * 1.2, "{} {}", step(&out), step(&sound));
}

#[test]
fn never_louder_nor_over_the_top() {
   for hz in [60.0, 160.0, 420.0, 1000.0, 3000.0, 9000.0] {
      for height in [0.01, 0.25, 1.0] {
         let sound = sine(hz, height, 2);
         let out = toned(&sound, |_| true);
         let end = 48_000..;
         assert!(rms(&out[end.clone()]) <= rms(&sound[end]) * 1.01, "{hz} at {height}");
         assert!(out.iter().all(|&x| x.abs() < 1.0));
      }
   }
   let silence = vec![0.0; 9600];
   assert_eq!(toned(&silence, |_| true), silence);
}

#[test]
fn a_recording() {
   let Ok(path) = std::env::var("CLIP") else { return };
   for path in path.split(',') {
      let sound: Vec<f32> = std::fs::read(path).unwrap().chunks_exact(2).map(|two| f32::from(i16::from_le_bytes([two[0], two[1]])) / 32_768.0).collect();
      let started = std::time::Instant::now();
      let out = toned(&sound, |_| true);
      println!("{:?} for {} s of sound", started.elapsed(), sound.len() / 48_000);
      std::fs::write(format!("{path}.toned"), out.iter().flat_map(|x| ((x * 32_768.0).round() as i16).to_le_bytes()).collect::<Vec<_>>()).unwrap();
   }
}
