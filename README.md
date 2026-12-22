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

After a PR merges into main, **Build Tamp DMG** runs twice. The PR run handles tagging and dispatches a separate run on `main` for the Apple Silicon build. Open the second run to check signing and download artifacts. You can also run it manually from Actions. Download the run artifact and unpack it to find the DMG and SHA-256 checksum. By default CI uses ad hoc signing, so Gatekeeper may block downloads. Enable Developer ID below for notarized builds. It still needs Homebrew FFmpeg and FFprobe.

To package the locally signed app from the previous section, install dmgbuild in a virtual environment and run the same packaging script as CI.

```sh
python3 -m venv target/dmg-tools
target/dmg-tools/bin/pip install dmgbuild==1.6.7
PATH="$PWD/target/dmg-tools/bin:$PATH" bash packaging/package.sh
cd target/release/bundle/dmg
shasum -a 256 -c Tamp-arm64.dmg.sha256
```

The installer opens a Finder window with the app on the left and an Applications shortcut on the right. The layout uses a custom background rendered at standard and Retina resolution during packaging.

### Tagging a release

Before merging a PR into `main`, add one of these labels. Create missing labels on the [Labels page](https://github.com/mssio/tamp/labels). For the first **v0.1.0** release, use **release:minor**.

| PR label | Starting from v0.0.0 | Starting from v1.2.3 |
| --- | --- | --- |
| `release:major` | v1.0.0 | v2.0.0 |
| `release:minor` | v0.1.0 | v1.3.0 |
| `release:patch` | v0.0.1 | v1.2.4 |
| No release label | Build only | Build only |

The [shared auto-tag workflow](https://github.com/mssio/github-workflows/tree/v1.0.0) picks the largest bump. It also recognizes `major`, `minor` and `patch` except on Dependabot PRs. Adding a label after merging has no effect. Fork PRs may lack permission to create tags. Use the next trusted PR for the release in that case.

The shared workflow creates the tag and GitHub Release with generated notes **before** packaging. The second run checks that the tag points to the expected merge commit in `main` history, then sets the app version in the build workspace. Only notarized installers and checksums are attached to releases. Ad hoc builds stay in Actions.

#### Recover a release with missing assets

If GitHub rejected a PR merge ref, keep the environment restricted to `main`. Once the dispatch fix is on `main`, open [Build Tamp DMG](https://github.com/mssio/tamp/actions/workflows/macos-dmg.yml) and choose **Run workflow**. Select `main`, enter the existing tag (for example `v0.1.0`) in **release_tag** and leave **merge_sha** blank to use the tagged commit. To pin an expected commit, supply its full SHA as well.

This uses the workflow from `main` to build the original tagged source. It creates no new tag. With Developer ID enabled, a successful run uploads the DMG and checksum to that release, replacing same-named assets. Verify both files on the release page.

### Enable Developer ID signing in GitHub Actions

Use this setup for an automatically signed and notarized DMG after each PR merges into `main`. You need repository admin access and an Apple Developer Program membership. GitHub runners cannot use your Mac’s login keychain directly.

#### 1. Restrict the release environment before adding secrets

Open [Tamp’s environments](https://github.com/mssio/tamp/settings/environments) and select **macos-release**. If it is missing, choose **New environment**, enter `macos-release` and click **Configure environment**.

Under **Deployment protection rules**, use these settings for unattended builds.

| Setting | Recommended choice | Effect |
| --- | --- | --- |
| Required reviewers | Unchecked | Builds start automatically. Enable this if you want someone to approve each run before it can access signing secrets. |
| Wait timer | Unchecked | No artificial delay. |
| Custom rules with GitHub Apps | Leave empty | Tamp needs no extra GitHub App. |
| Allow administrators to bypass configured protection rules | Unchecked | Keeps any approval rules you add later enforceable. |

Click **Save protection rules** if you changed these settings. Then configure **Deployment branches and tags** separately.

1. Change **No restriction** to **Selected branches and tags**.
2. Click **Add deployment branch or tag rule**.
3. Choose **Branch** and enter exactly `main` as the name pattern.
4. Click **Add rule**. Confirm that only the branch `main` appears. Leave tags empty.

This limits which refs can use the environment. Protect `main` separately and review changes to workflows and build scripts before merging. Any workflow on an allowed branch that targets this environment could request its secrets. See [GitHub’s environment guide](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments).

#### 2. Prepare your Apple signing identity

1. Open **Keychain Access → login → My Certificates**. Look for **Developer ID Application** with your team name and ID. Expand it to confirm that a private key appears underneath. Apple Development and Developer ID Installer certificates cannot sign this release.
2. If needed, have the Account Holder create a [Developer ID Application certificate](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/) in **Xcode → Settings → Apple Accounts → your team → Manage Certificates → +**. If the existing certificate lacks a private key, export it on the Mac that created it.
3. In Keychain Access, select the signing identity, choose **File → Export Items**, and save it as **Personal Information Exchange (.p12)** outside the repository. Set a strong export password and save it in your password manager.
4. In [Apple Developer membership details](https://developer.apple.com/account/), confirm the Team ID matches the certificate. At [account.apple.com](https://account.apple.com/), choose **Sign-In and Security → App-Specific Passwords** and generate one named `Tamp GitHub Actions`. Apple requires [two-factor authentication](https://support.apple.com/en-us/102654) for this.

#### 3. Add five environment secrets

On **Configure macos-release**, scroll to **Environment secrets**. For each row, click **Add environment secret**, enter the exact name and value, then click **Add secret**. Never commit the P12, paste credentials in chat or use your regular Apple Account password.

| Secret name | Value |
| --- | --- |
| `APPLE_CERTIFICATE` | Base64 text of the P12, copied with the command below |
| `APPLE_CERTIFICATE_PASSWORD` | Password you set when exporting the P12 |
| `APPLE_TEAM_ID` | Team ID from your Apple Developer membership |
| `APPLE_ID` | Apple Account email for that team |
| `APPLE_PASSWORD` | App-specific password generated for Tamp |

To copy the certificate without printing it, adjust the path to your export and run this in Terminal on your Mac.

```sh
openssl base64 -A -in "$HOME/Downloads/Tamp.p12" | pbcopy
```

Paste into the value for `APPLE_CERTIFICATE`, save it, then run `pbcopy </dev/null` to clear the clipboard. Base64 is reversible. Treat the copied text as a private key.

#### 4. Enable signing with a repository variable

Leave **Environment variables** on the current screen empty. Once all five secret names appear, open [Settings → Secrets and variables → Actions → Variables](https://github.com/mssio/tamp/settings/variables/actions).

1. Click **New repository variable**.
2. Enter `TAMP_DEVELOPER_ID` for **Name** and `true` for **Value**, without quotes.
3. Click **Add variable**. Leave this variable unset for ad hoc builds.

#### 5. Test signing without building Tamp

Open [Build Tamp DMG](https://github.com/mssio/tamp/actions/workflows/macos-dmg.yml), select **Run workflow** on `main`, check **Test Developer ID signing only** and leave the tag and SHA blank. The `signing` job imports the certificate, validates notarization credentials and signs a temporary ARM64 app with a secure timestamp and hardened runtime. It checks the signature and architecture, then deletes the app. It skips Rust, DMG creation, notarization submission and publication.

Signed builds run this check automatically before installing build tools. A failed check stops the build. If the environment requires reviewer approval, the signing and build jobs may each request approval.

#### 6. Test the first signed build

Once the [workflow](.github/workflows/macos-dmg.yml) is on the default branch, open [Actions → Build Tamp DMG](https://github.com/mssio/tamp/actions/workflows/macos-dmg.yml). Click **Run workflow**, select `main`, leave signing only unchecked and both text inputs blank, then click **Run workflow** again.

Check that **Sign with Developer ID and notarize the installer** succeeds. The [signing script](packaging/sign-release.sh) imports the certificate into a temporary keychain, signs the app and DMG, submits the DMG to Apple, staples the accepted ticket and verifies it before upload.

Download `Tamp-arm64-notarized-<run number>` from the run’s **Artifacts** section. Unzip it and run these checks from the extracted folder.

```sh
shasum -a 256 -c Tamp-arm64.dmg.sha256
xcrun stapler validate Tamp-arm64.dmg
```

Expect `Tamp-arm64.dmg: OK` and a successful ticket validation. With the tag and SHA blank and signing only unchecked, manual runs only upload an artifact.

| Symptom | What to check |
| --- | --- |
| Run waits for approval | Check **Required reviewers** and approve the pending deployment if intentional. |
| Job skipped or deployment blocked | Select `main` for manual runs and confirm the environment allows the branch `main`. |
| Artifact name contains `adhoc` | Check the repository variable name and value, then start a new run. |
| Missing credentials | Check all five secrets under `macos-release`. For a merged fork PR, try a manual run on `main` because fork events can lack secrets. |
| Signing identity error | Export a single Developer ID Application identity with its private key. Verify the Team ID and P12 password. |
| Apple authentication fails | Confirm the Apple Account belongs to the team and the app-specific password is current. |
| Notarization times out | Apple may still be processing after the 30-minute wait. Check submission history before retrying. |
