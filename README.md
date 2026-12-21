# Tamp

A local macOS video queue for Apple Silicon. Drop videos or folders, select a waiting row to set its encoder and quality, review warnings, then choose **Start queue**. AV1 and x265 share a CPU slot. VideoToolbox uses a second slot. Pause drains running work. Cancel stops an individual encode.

Outputs stay beside the originals with -av1.mkv, -x265.mov or -vt.mov suffixes. Tamp refuses replacement. Check output playback and metadata before deleting an original yourself. Structural checks cannot establish fidelity or guarantee HDR preservation.

## Recovering a damaged video

Tamp stops on decoding errors by default. Select a failed job to see the explanation and expand **View technical details** for the FFmpeg log. **Retry** repeats the strict checks. **Retry ignoring decoding errors** lets FFmpeg continue past recognized decoding errors for this job only. Choose **Start queue** if the queue is idle.

A successful recovery shows **Completed with warnings**. Check playback for skipped frames, glitches and audio sync before deleting the original. Recovery can still fail if FFmpeg cannot finish or the output fails validation.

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
codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/Tamp.app
```

The local build is for personal use. No signing credentials are stored here.

## Queue selection

Click a row for job details. Command-click toggles individual rows, Shift-click selects a range and Command-A selects all rows. Press Delete or use the inspector's removal button. Removal only changes the queue. Active jobs, originals and completed files stay intact. Open **Tamp → Settings…** with Command-comma.

## DMG builds

After a pull request merges into main, the Build Tamp DMG workflow builds the merged commit on Apple Silicon. You can also run it manually from Actions. Download the run artifact and unpack it to find the DMG and SHA-256 checksum. This workflow does not create a public GitHub Release. By default CI uses ad hoc signing, so Gatekeeper may block downloads. Enable Developer ID below for notarized builds. It still needs Homebrew FFmpeg and FFprobe.

To package the locally signed app from the previous section, install dmgbuild in a virtual environment and run the same packaging script as CI.

```sh
python3 -m venv target/dmg-tools
target/dmg-tools/bin/pip install dmgbuild==1.6.7
PATH="$PWD/target/dmg-tools/bin:$PATH" bash packaging/package.sh
cd target/release/bundle/dmg
shasum -a 256 -c Tamp-arm64.dmg.sha256
```

The installer opens a Finder window with the app on the left and an Applications shortcut on the right. The layout uses a custom background rendered at standard and Retina resolution during packaging.

### Enable Developer ID signing in GitHub Actions

1. In Xcode → Settings → Accounts, choose your paid team, open Manage Certificates and create a **Developer ID Application** certificate. In Keychain Access → My Certificates, export the identity with its private key to a password-protected P12 outside the repository.
2. In GitHub → Settings → Environments, create or configure **macos-release**. Under deployment branches and tags, allow only the branch **main**. Restrict changes to main and review changes to workflows and packaging code before merging. Required reviewers add a manual approval step if desired.
3. Add these five **environment secrets** to macos-release. Never commit signing material, paste credentials in chat or use your normal Apple password.

| Name | Value |
| --- | --- |
| APPLE_CERTIFICATE | Base64 of the exported P12. On macOS use `openssl base64 -A -in "$HOME/Downloads/Tamp.p12" \| pbcopy` with your export path. Clear the clipboard afterward. |
| APPLE_CERTIFICATE_PASSWORD | P12 export password |
| APPLE_TEAM_ID | Team ID from Apple Developer membership details |
| APPLE_ID | Apple Account email for that team |
| APPLE_PASSWORD | App-specific password generated at https://account.apple.com |

4. Under GitHub → Settings → Secrets and variables → Actions → Variables, add **repository variable** `TAMP_DEVELOPER_ID` with value `true`. Only enable after configuring the environment. Leave unset for ad hoc builds.
5. Run **Build Tamp DMG** manually on main for the first test. When enabled, missing secrets, an invalid identity or a failed Apple check stop the build. Fork PR events may lack secrets. If necessary, run the workflow manually on main after merging. Apple may continue processing a submission after the workflow's 30-minute wait expires.

The signing step uses a temporary Keychain. It selects the matching Developer ID Application identity, signs Tamp with hardened runtime, signs the custom DMG, submits it to Apple and staples the accepted ticket to the DMG. It verifies the result and refreshes the checksum before upload. The app inside the DMG still requires FFmpeg and FFprobe.
