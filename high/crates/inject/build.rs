#[path = "../loader/winres.rs"] mod winres;

use std::{
   env, fs,
   io::{self, Write as _},
   path::{Path, PathBuf},
};

use lzma_rust2::{FilterType, XzOptions, XzWriter};
use sha2::{Digest as _, Sha256};

/// Runs without elevation, and tells Windows it knows Windows 10, so no
/// compatibility shims apply. Common Controls 6 has the task dialog that asks
/// which of several Discord installs to start.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

/// Packs `HIGH_LOADER` for the launcher to carry, with the hash it has unpacked.
fn pack_loader() -> io::Result<()> {
   println!("cargo::rerun-if-env-changed=HIGH_LOADER");
   // Without it the launcher's own `env!` says what is missing.
   let Some(path) = env::var_os("HIGH_LOADER") else {
      return Ok(());
   };
   println!("cargo::rerun-if-changed={}", Path::new(&path).display());
   let loader = fs::read(&path)?;
   let out = PathBuf::from(env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?);
   let mut options = XzOptions::with_preset(9);
   if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
      options.prepend_pre_filter(FilterType::BcjX86, 0);
   }
   let mut writer = XzWriter::new(Vec::new(), options)?;
   writer.write_all(&loader)?;
   fs::write(out.join("loader.xz"), writer.finish()?)?;
   fs::write(out.join("loader.sha256"), Sha256::digest(&loader))
}

/// Packs the plugins in the folder `HIGH_DIST` for the launcher to carry: one
/// `bundle.xz`, and the name and size of each file in it, in order. A build
/// without `HIGH_DIST` carries none.
fn pack_plugins() -> io::Result<()> {
   println!("cargo::rerun-if-env-changed=HIGH_DIST");
   let mut files = Vec::new();
   if let Some(dist) = env::var_os("HIGH_DIST") {
      println!("cargo::rerun-if-changed={}", Path::new(&dist).display());
      for entry in fs::read_dir(&dist)? {
         files.push(entry?.path());
      }
   }
   files.sort();
   let mut all = Vec::new();
   let mut lists = String::new();
   for (constant, extension) in [("PLUGINS", "wasm"), ("LIBRARIES", "dll")] {
      lists += &format!("const {constant}: &[(&str, usize)] = &[\n");
      for file in &files {
         if file.extension().is_none_or(|found| found != extension) {
            continue;
         }
         println!("cargo::rerun-if-changed={}", file.display());
         let bytes = fs::read(file)?;
         let name = file.file_stem().unwrap_or_default().to_string_lossy();
         lists += &format!("   ({name:?}, {}),\n", bytes.len());
         all.extend(bytes);
      }
      lists += "];\n";
   }
   let out = PathBuf::from(env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?);
   fs::write(out.join("bundle.rs"), lists)?;
   let mut writer = XzWriter::new(Vec::new(), XzOptions::with_preset(9))?;
   writer.write_all(&all)?;
   fs::write(out.join("bundle.xz"), writer.finish()?)
}

fn main() {
   pack_plugins().expect("HIGH_DIST is packed");
   pack_loader().expect("HIGH_LOADER is packed");
   winres::embed(
      winres::Kind::App,
      "high.exe",
      "high launcher for Discord Phoenix",
      Some(MANIFEST),
   );
}
