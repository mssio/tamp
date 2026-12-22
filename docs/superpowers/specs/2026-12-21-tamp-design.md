# Tamp for macOS — v1 design

21 December 2026 · Proposed for approval

## Purpose and boundaries

Tamp turns three personal FFmpeg recipes into a batch compressor for Apple Silicon Macs. The owner wants to learn Rust and practise hand-written CSS while compressing personal recordings for Apple and third-party players. They sometimes delete originals after reviewing results themselves. Tamp never edits or deletes a source, never overwrites an output and never silently treats a partial file as complete.

Use the existing Tauri v2 workspace, Rust/WASM frontend and Homebrew binaries. Sign local app builds with the existing Apple Development identity in Keychain, keep credentials and machine-specific identity configuration out of Git, retain io.mss.tamp and verify the signed app locally. Distribution, notarization, bundled tools, other platforms, NVENC, automatic original cleanup, arbitrary FFmpeg flags and resuming partway through an encode are outside v1.

The choices below reflect the brainstorming decisions. Sections marked **Proposed** detail additional defaults for review.

## Approaches

The owner chose **Leptos with a Tokio actor**. Leptos 0.8 already drives the scaffold. Its signals let individual rows react to progress. All four candidates support ordinary CSS. Yew offers a familiar React-like component model, Sycamore offers fine-grained updates with a smaller ecosystem, and Dioxus offers broader app tooling but lacks a listed Rust template in Tauri's scaffolder. None offered enough benefit to replace Leptos.

Three backend designs were considered.

- Shared state and worker threads start simply. Arc shares ownership and Mutex serializes access, but scheduling, saving and cancellation would need coordination across multiple owners.
- A synchronous actor owns the queue on one dedicated thread. Channels carry commands, but blocking child I/O and cancellation need extra coordination.
- The chosen Tokio actor owns the authoritative queue in one asynchronous task. Channels deliver requests one at a time while separate tasks drain pipes and wait for children. This adds async concepts but gives edits, scheduling and persistence one place to enforce rules.

## Working with Tamp

The main window uses the approved inspector layout and compact native macOS styling. Start centred at 1100 × 720 logical points, minimum 860 × 540 where space permits. Restore the previous frame, clamped to a visible display. Start the resizable right inspector at 300 points. Scroll it independently from the queue. Preserve readable controls at minimum width by shortening file labels first.

- Toolbar offers Add Files, default mode for new files, Start Queue or Pause Queue, and Settings. An empty queue invites file and folder drops. Show counts and total space saved in the footer.
- Queue columns show source, encoder and status. Use small cached frame thumbnails, compact rows, system type, monospaced technical values, blue selection and an accent line. Show resolution, duration, size, mode and quality. Truncate long names in the middle, keeping sequence numbers and extensions. Hover reveals the entire truncated name. Keyboard selection exposes the full name and path in the inspector.
- Selecting a waiting job shows source properties, compatibility notices, encoder selector, quality slider with numeric value and Reset, and proposed output path. Higher quality is always to the right. Changing settings never moves other rows. Running jobs show progress and ETA with Cancel. Finished jobs show both sizes, percentage saved and Reveal in Finder. Highlight size increases honestly. Failed jobs offer Retry, details and Copy Error.
- Provide reorder by dragging and keyboard actions, Remove, Duplicate Job with another mode, Copy Filename and Copy Path. Clearing history removes records only. Running jobs cannot be moved, removed or edited. The backend rechecks eligibility on every command.
- Open one separate Settings window via ⌘, or the gear. Reopening focuses it. General contains System (initial), Light and Dark appearance, completion notifications and a Power Management checkbox labelled **Prevent Mac from sleeping while encoding**. Default it on, persist the choice and apply changes immediately, even during an encode. Encoding contains default mode, per-mode quality defaults and factory reset. FFmpeg shows resolved executable paths, versions, validation and custom paths. Storage shows thumbnail cache usage and Clear Cache. Both windows reflect changes immediately. Use shared CSS variables and follow OS appearance changes in System mode.

## Import, scheduling and history

Recursively scan dropped directories off the UI thread. Ignore hidden entries and generated outputs during discovery. Accept explicitly dropped outputs. Naturally sort filenames. Probe videos for streams, duration, size, colour properties, metadata and chapters. Generate thumbnails asynchronously with bounded concurrency and placeholders. Cache by source identity and modification details. Missing thumbnails never prevent encoding.

A job is unique by source and mode, regardless of quality. Reject duplicates on import, duplication or mode change. Existing records remain until cleared. The stored default applies to new jobs only. Snapshot quality per job. Existing outputs are skipped, with a visible reason.

Adding to an idle queue never starts it. Start Queue dispatches the earliest eligible waiting job in each free slot. AV1 and x265 share one CPU slot. VideoToolbox has one hardware slot. Jobs may finish out of order. While running, newly ready jobs join automatically. Pause Queue stops dispatch and lets active jobs finish. Resume continues dispatch. Closing the main window keeps processing in the Dock. Reopening restores the queue.

**Proposed lifecycle details**

- Use stable job IDs and unique attempt IDs. States are inspecting, needs attention, waiting, running, cancelling, completed, failed, cancelled and skipped. Interrupted jobs return to waiting with a visible flag. Retry starts a new attempt from zero after revalidation. A paused or idle queue stays stopped after retry until explicitly started.
- Resolve paths before deduplication. Store file identity, size and modification time at inspection and recheck before dispatch and publication. If the source changes, invalidate approvals, block publication and require reinspection and explicit confirmation before encoding the replacement. Preserve historical results, treating a replacement as a new source while retaining destination collision checks. Skip directory symlinks during recursion. Reserve final paths separately to catch different inputs sharing a stem. Show conflicts before dispatch. Recheck the destination on publication.
- Show the already-target-codec badge without blocking. Require acknowledgement for known track loss, HDR, possible Dolby Vision loss or uncertain high dynamic range handling. Leave affected jobs out of dispatch until reviewed, including live additions. Refresh warnings when source or mode changes. Other jobs continue.
- An active run ends when no imports, eligible jobs or encodes remain. Include blocked jobs separately in the summary. User pause and system pause do not finish a run. Send one optional macOS notification per finished run, enabled by default subject to permission. Include counts and net bytes saved for successful attempts in that run. Keep the summary in-app if notification permission is denied.

## Encoding contract

Keep one backend definition per mode for display name, slot, filename, encoder arguments, quality semantics and supported pixel formats. Output goes beside the source, replacing only its last extension. Factory settings follow the supplied functions.

| Mode | Destination | Fixed arguments and initial quality |
| --- | --- | --- |
| AV1 CPU | stem-av1.mkv | -c:v libsvtav1 -crf 20 -preset 6 -pix_fmt yuv420p10le |
| HEVC CPU | stem-x265.mov | -hwaccel videotoolbox before input, -c:v libx265 -crf 16 -preset medium -tag:v hvc1 -c:a copy |
| HEVC hardware | stem-vt.mov | -hwaccel videotoolbox before input, -c:v hevc_videotoolbox -q:v 90 -tag:v hvc1 -c:a copy |

Only quality is adjustable. Lower CRF and higher q:v mean higher quality. HEVC preserves 8-bit or 10-bit source depth using encoder-supported formats. For ordinary 4:2:0 input, target yuv420p or yuv420p10le for x265 and nv12 or p010le for hardware, respectively. Flag unknown or unsupported depth instead of silently reducing it. AV1 always targets 10-bit. Detect HDR and Dolby Vision from available probe information. Do not promise HDR preservation or add automatic tone mapping.

**Proposed encoding details**

- Initial default AV1, following the mockup. Changing mode or duplicating into another mode loads that mode's current default. Job Reset uses the current per-mode default. Settings Reset restores factory values. Start with integer slider ranges of CRF 10–40 for AV1, CRF 10–32 for x265 and q:v 50–100 for hardware. These are proposed UI limits. Validate against installed encoders before exposing them. Keep the UI and backend on the same definitions.
- Explicitly map primary video, all compatible audio tracks and compatible subtitles. AV1 starts from the original copy-by-default policy, excluding data and retaining compatible attachments. Re-encode only the primary video. Warn before omitting extra video or unsupported streams. MOV copies only compatible tracks, with no implicit subtitle conversion. Request metadata and chapter copying in every mode via -map_metadata 0 and -map_chapters 0. Container limitations can still affect individual tags. Show omitted tracks by type and language when available. Treat uncertain compatibility conservatively. Never silently retry with fewer streams.
- Probe FFmpeg's capabilities and test mappings with representative recordings. If a requested encoder is unavailable, mark affected jobs unavailable and explain how to fix it. Validate the resulting video stream, expected codec and depth with ffprobe before publishing. This is a structural check, not proof of visual fidelity.
- Calculate savings as 100 × (input bytes − output bytes) / input bytes. Handle unavailable or zero sizes without division. Derive progress from output timestamps in FFmpeg progress records and probed duration. Smooth observed encoding speed for ETA. Show indeterminate progress when timing is missing. Only show completion after successful publication.

## Backend and application boundaries

**Proposed implementation**

Keep the root Leptos app, src-tauri native crate and a new shared workspace crate for serializable Job, JobStatus, Mode, mode descriptors, settings, requests and progress payloads. Keep executable paths, child handles, argument building and native platform calls out of WASM. Separate pure scheduling and recipe logic from Tauri adapters. Isolate macOS power, window lifecycle and hardware capabilities so future platforms can supply their own.

Tauri managed state holds a sender to the queue actor. Commands cover import, snapshots, reorder, mode and quality changes, duplicate, remove, retry, acknowledgement, cancellation, start, pause, settings and cache actions. Reply after validation with a result or actionable error. Worker tasks own their children. The actor holds cancellation controls and receives progress and exits tagged by attempt. Ignore late messages from obsolete attempts. Never block the actor waiting for a child or scanning a folder.

Subscribe before fetching a full snapshot on window load or recreation. Buffer changes during loading, discard already-applied revisions and refetch on gaps. Use ordered revisions for durable changes and coalesced progress events keyed by job and attempt. Refresh on focus to recover missed updates. UI state is a projection of backend state.

Resolve absolute paths for ffmpeg and ffprobe using validated overrides, /opt/homebrew/bin and /usr/local/bin without relying on shell PATH. Check executable identity, version and capabilities. Launch only these two trusted tools directly with separate OS arguments, null stdin and no frontend shell access. Use native system APIs for Finder, notifications and power management. Restrict the scaffold's opener permissions to what is actually needed. Every FFmpeg invocation uses -n and -nostdin. Encodes use -progress pipe:1 and drain stderr concurrently. Keep the last 100 stderr lines per failed attempt with a short explanation.

## Strict decoding policy

By default, stop the encode on reported decoding errors, including recoverable ones. Use FFmpeg -xerror and monitor error-level diagnostics so even a zero exit status cannot override a detected decoding error. Ordinary warnings alone do not constitute a decoding error. Latch failure before publication, stop and reap the process, remove the owned partial, retain diagnostics and mark the job failed. Continue the remaining queue. Structural checks cannot guarantee detection of silent corruption.

For a failed decode, explain the source error above the process termination details. Offer a strict retry and an explicit best-effort retry for that job only. Best effort omits -xerror and tolerates recognized decoder errors. Fatal diagnostics, other errors, unsuccessful exits and failed output checks still block publication. Label successful recovery “Completed with warnings” and advise checking playback. Preserve the original.

## Safety and recovery

**Proposed implementation**

- Store versioned queue history and settings JSON under app data. Serialize writes in order, atomically replacing via a same-directory temporary file. Save transitions and edits, not progress ticks. Preserve unreadable data for recovery and report persistence failures. Persist the attempt and its unique temporary output path before spawning.
- Write into a unique sibling temporary file retaining the real container extension. After exit success and validation, publish atomically with no replacement. Record a publishing phase so recovery can distinguish a finished rename from an interrupted encode. Never remove an existing final file. On launch reconcile only known app-owned temporary files, preserve ambiguous results for review and restore the entire queue without dispatch.
- Cancel signals the owning worker, stops and reaps its process, drains pipes and removes only its own partial before releasing the slot. Serialize cancellation against publication. Report cleanup errors. On explicit quit with active jobs offer Keep Encoding or Stop and Quit. Stop dispatch, stop and reap all children including probe and thumbnail work, clean partials, save history and release power before exit. Preserve interrupted jobs for restart. Test normal quit separately from forced termination. A hard crash bypasses normal cleanup, so avoid deleting a partial until its writer is known to have stopped.
- While sleep prevention is enabled and at least one encode is active, hold one macOS idle-sleep assertion across both slots, including while draining after Pause. Release it immediately when disabled, when the last encode stops for any reason or on quit. The display may still sleep. Never spawn caffeinate.
- System sleep can still occur through explicit sleep, lid closure or low battery. Sleep alone never fails, cancels or restarts a job. Preserve queue state and progress. On wake, reconcile the assertion, clear stale ETA and recalculate from fresh progress samples. Let surviving processes continue. Handle actual hardware, process or storage errors through the normal failure policy.
- Fail a bad input individually and continue. Pause new dispatch for shared failures such as missing tools, full storage or persistence errors. Stop affected writers when continuing is unsafe. Retain unaffected work where safe, explain remediation and require explicit resume.

## Verification and remaining discretion

Unit-test recipe arguments and ordering, unusual paths, suffix collisions, stream decisions, quality direction, bit depth, progress parsing, unknown durations, savings, queue invariants, stale events, pause and retry, settings snapshots and JSON recovery. Test a recoverable decoding error followed by a zero exit status. Assert failure, cleanup, no publication and dispatch of the next job. Test cancellation races and exclusive publication against real temporary files. Use fake worker messages for deterministic scheduler tests.

On Apple Silicon run short real fixtures through all three modes. Include multiple tracks, incompatible subtitles, HDR, 8-bit and 10-bit, a damaged but partly decodable recording, an invalid file, an existing output and a path with quotes, spaces and dollar signs. Verify stream results, clean cancellation, quit and relaunch, no remaining children, assertion release and Finder launch without shell PATH. Toggle sleep prevention during two active encodes and verify persistence after relaunch. Manually sleep and wake during each mode, verifying progress, ETA recovery and actual error reporting. Compare sequential and two-slot throughput. Check local signing, both windows, keyboard access, tooltips, long paths, theme changes, notifications and resizing at minimum and default sizes by hand.

The builder may choose module names, CSS tokens, icons, cache eviction limits, progress cadence, precise error text and testing utilities. Verify platform-specific capabilities with the installed tools before implementation decisions depend on them. Implementation planning follows approval.
