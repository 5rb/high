//! Packs everything in `../phoenix-plugins/dist` for the program to embed: one
//! compressed `bundle.xz`, and the name and size of each file in it, in order.

use std::{
   env,
   fmt::Write as _,
   fs,
   io::Write as _,
   path::{Path, PathBuf},
};

use lzma_rust2::{XzOptions, XzWriter};

fn main() {
   let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../phoenix-plugins/dist").canonicalize().expect("packed plugins");
   println!("cargo::rerun-if-changed={}", dist.display());
   let mut files: Vec<_> = fs::read_dir(&dist).expect("packed plugins").map(|entry| entry.expect("an entry").path()).collect();
   files.sort();
   let mut all = Vec::new();
   let mut list = |constant: &str, extension: &str| {
      let mut text = format!("const {constant}: &[(&str, usize)] = &[\n");
      for file in files.iter().filter(|file| file.extension().is_some_and(|found| found == extension)) {
         println!("cargo::rerun-if-changed={}", file.display());
         let name = file.file_stem().and_then(|name| name.to_str()).expect("a plain name");
         let bytes = fs::read(file).expect("a packed file");
         writeln!(text, "   ({name:?}, {}),", bytes.len()).expect("memory");
         all.extend(bytes);
      }
      text + "];\n"
   };
   let text = list("PLUGINS", "wasm") + &list("LIBRARIES", "dll");
   let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it"));
   fs::write(out.join("bundle.rs"), text).expect("the list");
   let mut writer = XzWriter::new(Vec::new(), XzOptions::with_preset(9)).expect("a packer");
   writer.write_all(&all).expect("memory");
   fs::write(out.join("bundle.xz"), writer.finish().expect("memory")).expect("the bundle");
}
