# macOS port

Nothing here has been compiled or run: it was written without a Mac, a cargo, or `vendor/zed`. The first CI run is the first test.

## Audit: what already worked

Most platform code already has an "other platform" arm (`not(any(windows, target_os = "linux"))` or `unix`), so macOS takes the
stubs: tray, notifications, global hotkeys, idle time, spell check, process/game detection, camera, screen share, hardware
video encode/decode (openh264 and rav1d software paths remain), color-scheme watcher, memory pressure, hid-to-tray.
`dc-rpc` (unix socket) and the single-instance socket (`app/src/instance/unix.rs`) are plain unix. `cpal` uses CoreAudio.
`gpui_platform` already depends on `gpui_macos`/`gpui_apple` for macOS (Cargo.lock has them; no feature needed).

## Audit: what was wrong or missing, and what changed

| Area | Finding | Change |
|---|---|---|
| Cargo | no macOS target table | `app/Cargo.toml`: `[target.'cfg(target_os = "macos")'.dependencies]` (gpui_platform); `crates/dc-auth/Cargo.toml`: `security-framework = "3"` (new to Cargo.lock; CI resolves it) |
| Token storage | macOS fell to `NoStore` | `dc-auth/src/credentials.rs`: login-keychain generic passwords. No plaintext fallback |
| Data folder | non-Windows used `~/.config` | `storage.rs`: `~/Library/Application Support/phonyx`; sekai-stickers cache `~/Library/Caches/phonyx` |
| Assets | looked only beside the exe | `main.rs::assets_in`: also `Contents/Resources/app/assets` |
| Relaunch | waited on `/proc/<pid>` | `relaunch.rs`: `kill -0` on macOS |
| Window | Windows-style own buttons and transparent title bar | macOS keeps the native title bar (`appears_transparent` false), `window_frame::own_window_controls` false, closing the main window quits |
| Updater | Windows setup and Linux AppImage only | `updater.rs`: `Asset::MacApp`: release asset `phonyx-<v>-macos-<arm64\|x86_64>.zip` plus its signed `.manifest` (same format and key as the AppImage's); download, verify, unpack with `ditto`, swap the bundle, reopen with `open -n`. Only for a bundle outside `/Volumes` and App Translocation |
| Packaging | none | `xtask/src/package_macos.rs`, `cargo xtask package-macos [--allow-dirty] [--channel nightly] [--arch arm64\|x86_64]`; CI job `macos` in `build.yml` |

## Not done (still broken or stubbed on macOS)

- Open on startup: `autostart.rs` takes the `unix` arm and writes an XDG `.desktop` file, which macOS ignores. Needs a LaunchAgent.
- `discord://` links: no `CFBundleURLTypes` in Info.plist and no `on_open_urls` handler (Apple events, not argv). `register_protocol` writes a useless `.desktop` file.
- Keyboard shortcuts use Ctrl throughout (about 1800 sites); Cmd does not work.
- The title bar's left side was not given room for traffic lights because the native title bar is used (double title bar).
- No tray/dock menu, no notifications, no global push-to-talk, no screen share, camera, or hardware codecs.
- Voice/microphone permission prompts rely on the Info.plist usage strings; not exercised.
- Not signed with a Developer ID and not notarised: Gatekeeper requires right click, Open. An ad-hoc signature changes with every build, so macOS may ask again for keychain access after an update, and App Translocation disables self-update until the app is moved to Applications.
- Releases: like Linux, the CI job only uploads artifacts; the zip and manifest must be attached to the GitHub release by hand for the updater to see them.
- `autostart.rs`/`relaunch.rs` tests and the `app/src/ui/*` `not(windows)` arms were read, not checked.

## Guesses to verify first

`gpui_apple` compiles Metal shaders with `xcrun metal` (CI tries to install the Metal toolchain); `security-framework` 3 API names; `Application`-level URL handling in this gpui revision; `macos-13` runner availability.
