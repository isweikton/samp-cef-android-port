# Build notes

## Android client

Requirements:

- stable Rust with `aarch64-linux-android` and `armv7-linux-androideabi`;
- Android NDK r26 or newer, `ANDROID_NDK_HOME` pointing to it;
- `cargo-ndk` (`cargo install cargo-ndk`);
- Android Gradle Plugin 8 and JDK 17 for the `android/runtime` module.

Build `libsampcef.so` for both ABIs into `android/runtime/src/main/jniLibs/`:

```sh
android/scripts/build-core.sh
```

On Windows:

```powershell
android/scripts/build-core.ps1
```

Options: `--debug` / `-DebugBuild`, `--abi <armeabi-v7a|arm64-v8a>` / `-Abi`, `--api <level>` /
`-Api` (24 by default), `--output <dir>` / `-Output`. Release builds are stripped with the NDK's
`llvm-strip`. `arm64-v8a` is linked with 16 KB page alignment (`.cargo/config.toml`), as Google
Play requires for new apps.

`android/runtime` is an Android library module. Include it from the client's Gradle settings (see
`android/integration/buy21/README.md`); it adds `libsampcef.so`, `assets/sampcef/bridge.js`, and
the `androidx.webkit` dependency to the APK.

## Tests and linting

Unit tests of the client core run on the host:

```sh
cargo test --package cef-android
```

Clippy for an Android target:

```sh
cargo ndk -t arm64-v8a -P 24 clippy --package cef-android --package cef-api -- -D warnings
```

## SA:MP server plugin

Linux:

```sh
rustup target add i686-unknown-linux-gnu
cargo build --release --package cef-server --target i686-unknown-linux-gnu
```

Windows:

```sh
rustup target add i686-pc-windows-msvc
cargo build --release --package cef-server --target i686-pc-windows-msvc
```

The server is unchanged from the Windows project and serves PC and Android clients at the same
time.

## open.mp component

Default local build:

```sh
scripts/build-openmp-component.sh --openmp-root /path/to/open.mp
```

Build and install into a server:

```sh
scripts/build-openmp-component.sh \
  --openmp-root /path/to/open.mp \
  --server-root /path/to/omp-server
```

Add `--clean` for a clean rebuild. The open.mp checkout can also be provided through `OPEN_MP_ROOT`. Installed component artifacts go into `<server>/components`; the component load name is `CEF`.

See `openmp-component/README.md` for direct CMake commands and configuration details.
