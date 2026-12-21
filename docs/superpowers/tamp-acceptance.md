# Tamp acceptance log

21 December 2026 · Apple M2 · macOS 27.3 · Rust 1.95.0 · Trunk 0.21.14 · Tauri CLI 2.13.1

## Automated evidence

- Cargo formatting, workspace tests and WASM build passed. The optional hardware test ran separately with Homebrew FFmpeg and FFprobe.
- Disposable two-second 640 × 360 recordings, two AAC tracks, chapters, Unicode, quote, space and dollar in the path. All three encoders completed with expected codecs, depth, chapter presence and both audio tracks. Source bytes were unchanged. The HDR fixture required review and HEVC reported incompatible subtitle omission.
- Damaged input failed without a published output. Invalid input failed separately. Existing output bytes survived. No attempt directory remained in the test folder.
- Simulated power transitions, post-wake ETA reset, frame clamping, stale progress, restart reconciliation, cancellation, duplicate paths and exclusive rename passed unit checks.
- A single 10-second 720p synthetic test with AV1 and hardware HEVC to null outputs took 4.34 s sequential and 5.65 s concurrent during other builds. This is a smoke test, not a throughput guarantee.

## Manual checks

Physical sleep was intentionally skipped to avoid interrupting the host. A simulation cannot prove VideoToolbox session survival. Repeat on each encoder with a disposable long input. Check continued progress or a genuine device error, and a fresh ETA after wake.
The signed bundle passed strict verification for Apple Development and io.mss.tamp. Launch Services opened the empty queue. Command-comma opened a separate Settings window showing the correct quality defaults, enabled power preference and both Homebrew tools. Remaining physical checks include active quit, Finder drop, theme and keyboard permutations, live assertion toggling and notification delivery.

## Review regression checks

The independent review found a crash between cleanup and journal replacement, duplicate imports during probing and blocking tool validation. Each regression failed before the fix and passed afterward. The workspace passed 19 tests, plus the separately run hardware test. One remaining limitation is that unreadable nested directory entries can be skipped without an error message.

After the fixes, strict signature verification passed again. Opened the rebuilt app, imported a disposable 18-second 720p MOV through the native picker, confirmed it stayed waiting, selected the inspector and started AV1 manually. The app reported 16.9 MB to 16.4 MB, 2.7% saved. FFprobe confirmed 10-bit AV1, the input matched the fixture byte for byte and the queue returned to zero jobs after removing the test record. The encode finished before the manual cancel action. The automated process cancellation test passed independently.
