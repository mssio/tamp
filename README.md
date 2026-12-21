# Tamp

A local macOS video queue for Apple Silicon. Drop videos or folders, select a waiting row to set its encoder and quality, review warnings, then choose **Start queue**. AV1 and x265 share a CPU slot. VideoToolbox uses a second slot. Pause drains running work. Cancel stops an individual encode.

Outputs stay beside the originals with -av1.mkv, -x265.mov or -vt.mov suffixes. Tamp refuses replacement. Check output playback and metadata before deleting an original yourself. Structural checks cannot establish fidelity or guarantee HDR preservation.

## Development

Use Xcode command line tools, Rust with the wasm32-unknown-unknown target, Trunk, Tauri CLI 2 and Homebrew FFmpeg with ffprobe, libsvtav1, libx265 and hevc_videotoolbox. Both binaries are located independently. Override paths only with trusted tools in Settings. The development server uses localhost port 1420.

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.21.14 --locked
cargo install tauri-cli --version '^2' --locked
NO_COLOR=true cargo tauri dev
```

The root Leptos app consumes tamp-shared alongside the native tamp crate. Follow a request from src/bridge.rs through src-tauri/src/commands.rs into actor.rs. The actor owns queue state. Its workers own FFmpeg processes and report results using job and attempt IDs. Settings and history live in the app data directory under io.mss.tamp.

## Verification

```sh
cargo fmt --all -- --check
cargo test --workspace
NO_COLOR=true trunk build
cargo test -p tamp --test media real_media_contract -- --ignored --nocapture
```

The last command generates disposable media and requires VideoToolbox hardware. See [acceptance notes](docs/superpowers/tamp-acceptance.md).

## Local signed build

With one Apple Development identity available in Keychain, run the following in a subshell. Choose the intended identity explicitly if several are present.

```sh
(
  export APPLE_SIGNING_IDENTITY="$(security find-identity -v -p codesigning | awk -F'"' '/"Apple Development:/{print $2;exit}')"
  test -n "$APPLE_SIGNING_IDENTITY" || exit 1
  NO_COLOR=true cargo tauri build --bundles app
)
codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/tamp.app
```

The local build is for personal use. No signing credentials are stored here.
