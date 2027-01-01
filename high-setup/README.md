# high-setup

Installs high into Discord Phoenix together with its 112 plugins. Everything is inside the program, so it downloads
nothing. high's loader is a modified build of [Sunbird](https://github.com/sunbird-tools/sunbird) (`../high`,
EUPL 1.2). A plugin that is new arrives turned off. Turn it on in Discord under Settings > high.

The plugins are:

- 46 written for high (`../phoenix-plugins`): most are ported from Vencord.
- 56 of Sunbird's own that do what a Vencord plugin does (`../high/plugins`, the names are in `vencord.txt`).
- 10 of its community's, for the same reason (`../community-plugins`).

- `high-setup.exe` installs or updates. Your choices are kept, plugins you added yourself stay, and plugins an
  earlier high-setup placed that this one no longer has are removed.
- `high-setup.exe --uninstall` removes high and the plugins this program added.
- `--discord <folder>` picks another Discord install.
- `--files-only` places the plugins without starting the launcher.

Discord's own files are not changed, but high points Discord's shortcuts at its launcher.

high.exe offers a newer high from GitHub when it was built with `HIGH_RELEASE`. When Discord moves past the builds in `../high/web/discord.json`, it has to
be built again from newer source.

Build, in this order (`HIGH_VERSION` is `../high`'s version, such as `2026.12.22.1954-3b302f7-pre.1`):

1. In `../phoenix-plugins/high-audio/native`: `cargo build --release`. Copy the DLL to
   `../phoenix-plugins/dist/high-audio.dll` and its SHA-256 to `../phoenix-plugins/high-audio/native.sha256`. The same
   for `better-microphone`, `vc-narrator` and `hide-dms-while-sharing`.
2. In `../community-plugins/mention-avatars/native`: the same, to `mention-avatars.dll`. Use the `sunhook-sys` in
   `../high/vendor`, and set `MENTION_AVATARS_NATIVE_WINDOWS_X86_64_URL` (any https address) and `.._SHA256` for step 3.
3. Pack all plugins into `../phoenix-plugins/dist` with `../high`'s `plugin-pack`. This program embeds that folder.
4. In `../high`: `cargo build --release -p phoenix-loader` with `SUNBIRD_VERSION` (without `-pre.1`) and
   `SUNBIRD_PRERELEASE=1` set. This needs LLVM's `clang-cl`.
5. In `../high`: `cargo build --release -p phoenix-inject` with `HIGH_LOADER` set to that DLL, and `HIGH_VERSION`, and `HIGH_DIST` set to `../phoenix-plugins/dist`. For a release, set `HIGH_RELEASE` to its version, such as `1.1.0`, and publish it with the tag `v1.1.0` and the file name `high.exe`, which is where older ones look. The `high.exe` this makes carries every plugin and is the one file to send to someone.
6. Here: `cargo build --release` with `HIGH_EXE` set to that program, and `HIGH_VERSION`.

Paths of the computer that builds end up in the programs. To keep your user name out, build in a folder outside your
home, such as `C:\build`, with `CARGO_TARGET_DIR` there too, and set `RUSTFLAGS` to
`--remap-path-prefix=<your home>=home`. The C code's paths are UTF-16 text, so look for those too when you check.
