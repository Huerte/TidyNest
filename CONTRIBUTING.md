# Contributing

Thanks for helping with TidyNest. Bug reports, ideas, docs fixes and code are all welcome.

Security problems, and anything that could lose someone's files, go through [SECURITY.md](SECURITY.md).

## Project layout

```
core/                 the engine, with no window: everything that touches files
  src/organize/       tidy: decide what each thing is, preview, move, undo
  src/search/         find: the index of file names, matching, saving
  src/clean/          clean: what can go, and removing it safely
  src/usage.rs        what fills the drive
  src/pack/           zip, unzip, shrink and old things to zip
  src/bin.rs          the bin used on phones
  src/sys.rs          what differs between Windows and Android
  src/history.rs      the numbers on the dashboard
  tests/              the safety rules, as tests on real folders
app/                  the Windows and Android app (Tauri)
  src/platform/       what only Windows or only Android can do
  gen/android/        the Android project: permissions and MainActivity.kt
  src/commands/       what the window can ask the engine for
  src/indexer.rs      keeps the search index up to date
  ui/                 the window (plain HTML, CSS and JavaScript, no build step)
    phone/            what only a phone uses. build.rs leaves it out of Windows, through dist/
tools/                screenshots.mjs makes the pictures in the docs, with made-up data
docs/                 guides for people who use TidyNest
```

## Running from source

You need [Rust](https://rustup.rs) and the Microsoft C++ Build Tools (**Desktop development with C++**).

```powershell
cargo run -p tidynest
```

Tests:

```powershell
cargo test -p tidynest-core
```

Pictures, after a change in `app/ui` (needs Node 22 and Microsoft Edge). Without a folder name it updates `docs/images`, where each picture is the PC window with the phone in front. With a folder name it writes them there, plus the largest text size for checking:

```powershell
node tools/screenshots.mjs screens
```

The installer, in `target\release\bundle\nsis\`:

```powershell
cd app
npx "@tauri-apps/cli@2" build
```

## The Android app

You also need Android Studio with the NDK, and `rustup target add aarch64-linux-android armv7-linux-androideabi` and `cargo install tauri-cli --version "^2" --locked`. Set `ANDROID_HOME`, `NDK_HOME` and `JAVA_HOME`, then, in `app`:

```powershell
cargo tauri android build --apk --target aarch64 armv7
```

To sign with your own key, create `app/gen/android/keystore.properties` with `storeFile`, `keyAlias` and `password`. It is ignored by git. Without it the build is signed with the debug key.

## Rules that keep files safe

- Tidy only renames. It never copies, overwrites or deletes. The undo record is saved before the first move.
- Clean deletes for good only what an app or tool makes again. Everything else goes to the Recycle Bin and is never ticked from the start.
- A folder name alone is not proof. `node_modules` also needs a lock file, `target` needs a `Cargo.toml`, and folders saved in git stay.
- Every item is checked again right before it is removed.
- A new rule needs a test for something that looks alike but must stay.

## Making a release (for me)

The [release workflow](.github/workflows/release.yml) builds and attaches `TidyNest-Setup.exe`, `TidyNest-Portable.exe`, `TidyNest.apk` and `SHA256SUMS.txt`.

Before the very first release, create the Android key once and keep a copy somewhere safe: if it is lost, phones can no longer update.

```powershell
keytool -genkeypair -v -keystore tidynest-release.jks -alias tidynest -keyalg RSA -keysize 4096 -validity 10000
```

Then add the three secrets named at the top of the workflow file.

1. Change `version` in the root `Cargo.toml` (the only place), run `cargo check`, and add the date in [CHANGELOG.md](CHANGELOG.md).
2. Commit, then push a tag: `git tag v1.0.0` and `git push origin v1.0.0`.
3. Watch the run in the [Actions tab](https://github.com/Huerte/TidyNest/actions). When it is green, the release has all the files.

## Pull requests

1. Fork the repo and create a branch.
2. Keep the change small and focused on one thing.
3. Test it, and open a pull request that says what changed and why.

In the app and the docs, write for people who are **not technical** and whose first language is **not English**. In the app, a picture or a number beats a sentence.

## License

By contributing you agree that your work is released under the [MIT License](LICENSE).
