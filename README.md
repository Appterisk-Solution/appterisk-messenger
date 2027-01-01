# Appterisk Messenger

## Linux desktop (experimental)

The Linux build uses GTK 3 and WebKitGTK 4.1. Each account has its own persistent browser directory under `$XDG_DATA_HOME/com.appterisk.messenger` (normally `~/.local/share/com.appterisk.messenger`). Removing an account retains its browser data. Sign out on the service before removing an account if you want to end that session.

### Build on Ubuntu

Use recent Node.js (tested with 26) and stable Rust with Cargo. Install the native development packages, then run these commands from the repository root.

```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libdbus-1-dev xdg-utils gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav python3-pyside6.qtwebenginewidgets qt6-wayland
npm ci
npm run tauri build
```

Run the binary directly with `./src-tauri/target/release/appterisk-messenger` or install the generated package with `sudo apt install ./src-tauri/target/release/bundle/deb/*.deb`. For development use `npm run tauri dev`. Build on the oldest Linux distribution you plan to support because newer builds may depend on a newer glibc.

### WhatsApp calls on Linux

Select a WhatsApp account and click **Calls** in the top bar. Link **Appterisk Calls** once from **WhatsApp → Linked devices** on your phone. Use the same WhatsApp identity as the selected account. The call window uses a separate Qt WebEngine profile because the Ubuntu WebKitGTK build tested here lacks WebRTC peer connections. The original chat and its sign-in stay intact.

Keep Appterisk Calls open before a call arrives. Answer there, even if the chat window also rings. A call already ringing in another window cannot be transferred. Allow microphone access for voice and camera access for video. Closing Calls, locking Appterisk or quitting ends active calls. Switching accounts keeps existing call windows open. The call window requires PySide6 Qt WebEngine 6.8 or newer and the Qt Wayland plugin on Wayland. [WhatsApp Web calling](https://faq.whatsapp.com/2092488194268012/?cms_platform=web) depends on rollout to the linked account. Check real incoming calls after linking.

### Linux verification and limits

- On Ubuntu 26.04 x86-64 under X11, the WhatsApp, Telegram and Discord sign-in screens loaded in separate accounts. Real sign-in, session retention after login, messaging, media and Wayland still need testing.
- Drag one local PDF (up to 32 MiB) from Files into the open chat. Review the attachment before sending. For multiple files or larger PDFs, use the attachment picker. On WhatsApp, a drop can briefly open the **+** menu to select **Document**. This path was confirmed in a linked WhatsApp chat on Ubuntu 26.04 with Wayland. Appterisk leaves the final Send action to you. The WhatsApp account permits its official PDF thumbnail and viewer pages on `webtp.whatsapp.net`.
- Copy a screenshot or copy an image from an editor, click the chat composer, and press **Ctrl+V** or **Shift+Insert**. The native right-click menu also offers **Paste image** when available. Linux supports PNG, JPEG, WebP and GIF clipboard images up to 32 MiB. For a file copied from a file manager, use the service’s attachment picker.
- The Ubuntu package includes GStreamer dependencies for H.264 animations, the WebVTT subtitle encoder and the video sink WebKit uses. If you run the binary directly, check the latter two with `gst-inspect-1.0 webvttenc` and `gst-inspect-1.0 fakevideosink`. Clicking a link that opens an in-memory attachment in a new tab starts a download. Use **Settings → Downloads → Recent downloads → Open** to launch a completed GIF or MP4 in your default viewer.
- In **Settings → Downloads**, choose a folder or keep the default save prompt. Transfers use a private staging directory. Existing filenames receive a numbered suffix. Cancel transfers from the download list. Locking the app cancels active transfers.
- For WhatsApp activity alerts, enable individual accounts in **Settings → Notifications**. Turn on message notifications in WhatsApp Web. Disable **Hide message previews** to show the sender and text supplied by WhatsApp in desktop notifications. When no provider notification arrives, increases in unread chats can trigger a generic alert after a 30-second warmup. They require a desktop notification service. Sound and click actions depend on the desktop. Telegram and Discord alerts are unavailable.
- Local test fixtures verified saving, cancellation, duplicate filenames and notification routing. Check real attachments and alerts after linking an account.
- In the chat view, only enabled WhatsApp accounts can receive browser notification permission. The separate Calls window prompts for microphone and camera access. Launch at login, automatic inactivity locking and the Windows diagnostics panel are unavailable. The manual application lock remains available. Install updates manually.
- Tauri’s tray library can print a deprecation warning for `libayatana-appindicator` at startup. The warning also appears on clean runs.
- Tray visibility depends on the desktop's AppIndicator support. Confirm you can see the tray menu before enabling close to tray. The package advertises messaging links without changing your default handlers.
- Run `npm test` and `cargo test --locked --manifest-path src-tauri/Cargo.toml`. To check the desktop manually, add two test accounts, switch between them, resize the window, open and close Settings, then quit and reopen. Check that each account keeps its own session and that the selected account returns without covering the sidebar or dialogs.

## Windows updater (0.5.0)

The Rust-side updater and **Settings > Updates** are implemented. See [release verification](RELEASE_VERIFICATION_0.5.0.md), [GitHub feeds](UPDATE_SERVER.md), [release guide](RELEASE_GUIDE.md) and [signing/recovery](CODE_SIGNING.md). Tauri signatures and Windows publisher signing are separate; Authenticode is currently unavailable. The isolated two-version installed-updater test passed; real-account post-upgrade acceptance remains pending. Stable publication is gated; Beta is for explicitly opted-in testing. Existing messaging implementations remain limited to WhatsApp, experimental Telegram and experimental Discord.

## Prior v0.4.0 implementation

A Windows account manager displaying official WhatsApp Web and experimental Telegram WebK/Discord through independent native WebView2 profiles. Rust, Tauri 2, Vue 3, TypeScript, Tailwind CSS, Pinia and SQLite; no Electron, CEF, unofficial WhatsApp API or external backend.

The user-verified v0.3.0 baseline is tagged `v0.3.0-stable`. All v0.3.0 manual acceptance results, including three accounts through three full restarts, are user-confirmed. Development continues on `feature/multi-platform`.

This is an incremental v0.4.0 validation stage, not the completed multi-service release. Add account offers WhatsApp, **experimental Telegram** and **experimental Discord**. Other proposed services are visibly unavailable until their sequential implementation and real provider validation. Telegram plus the three WhatsApp accounts passed the three-restart login checkpoint by user confirmation; other Telegram features remain unverified. Telegram uses the official [WebK client](https://telegram.org/apps), normal provider authentication, a new empty UUID profile and default browser identity. No provider compatibility is inferred from synthetic tests. See [platform compatibility](docs/PLATFORM_COMPATIBILITY.md) and [current verification](docs/RELEASE_0.4.0.md).

Schema v3 preserves account IDs, original profile keys, settings, ordering and permission decisions. Browser profiles are never moved or copied. **Schema downgrade to v0.3.0 is refused after first v0.4.0 launch.** Keep the stable source checkpoint for reference, not as an executable downgrade against migrated metadata.

## Install and accounts

The installed executable is `%LOCALAPPDATA%\Appterisk Messenger\appterisk-messenger.exe`. Release artifacts:

- `src-tauri/target/release/appterisk-messenger.exe`
- `src-tauri/target/release/bundle/nsis/Appterisk Messenger_0.4.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/Appterisk Messenger_0.4.0_x64_en-US.msi`

Installers are unsigned. The staged 0.3.0 to 0.4.0 NSIS upgrade passed with 3,303 existing profile files unchanged during installation; metadata comparison also passed after migration. Telegram and all three WhatsApp accounts passed real post-upgrade login persistence across three full restarts by user confirmation. Discord acceptance remains pending. See [0.4.0 verification](docs/RELEASE_0.4.0.md). The NSIS upgrade from 0.2.0 passed with all 2,995 existing profile files unchanged in count, size and modification time during installation. The installed payload matches the final NSIS package. This is filesystem preservation evidence, not a claim that manual authentication or notification tests passed. MSI upgrade, signing, automatic updates and other operating systems are not claimed verified.

Add and name accounts, or explicitly adopt an existing compatibility profile in place. Adoption never copies or migrates browser authentication databases. Click sidebar icons to switch; right-click or use Account options to rename, customize, reload, reorder or remove. Drag icons or use Settings → Accounts up/down controls to reorder. Removal requires confirmation and retains browser data; unlink through WhatsApp Linked devices on the phone if desired. Original compatibility profiles can be adopted again. Account count has no artificial software limit.

## Notifications and unread indicators

1. Enable each account under **Settings → Notifications**. Existing per-account preferences are preserved, including disabled notifications.
2. Under **Privacy and Security**, select that account and explicitly allow **Notifications**, or approve the origin-scoped prompt when WhatsApp requests access. Permission changes reload that account. WhatsApp's own notification settings and Windows notification settings must also permit delivery.
3. Global notifications, Do Not Disturb, sound and hidden previews are configurable. Hidden previews are on by default. Locking always hides new notification previews.

Only genuine WebView2 `NotificationReceived` events produce native Windows notifications. No test-message button, fabricated message events, JavaScript Notification replacement or private WhatsApp API is used. Toasts identify the configured account; clicking uses a validated local activation URI and selects that existing account, subject to the application lock. Payload text is bounded and XML-escaped; provider URLs, icons and actions cannot choose application commands. Duplicate native notification objects are suppressed; identical content from distinct notifications is not deduplicated as though it were the same message.

When previews are enabled, text from actual provider notifications is passed to Windows in memory; Windows may retain notification content in its own notification history. Appterisk does not write message content to SQLite or logs. Existing host toasts are cleared when locking, disabling notifications, entering DND, changing privacy mode or quitting.

Telegram and Discord currently use a generic activity dot from genuine native notifications; numeric title parsing is not claimed. WhatsApp unread numbers use narrowly recognized WhatsApp document-title signals and can represent unread chats rather than messages. Unrecognized titles do not invent a count or clear a known indicator. A real notification can set a generic dot. The tray shows a red activity dot and aggregate tooltip; `+` indicates additional unread activity without an exact count. Provider changes can invalidate these signals. Real incoming-message and read-state acceptance must be confirmed separately.

## Background and tray

All restored accounts initialize after the shell is ready and unlocked. Existing controllers are reused on switching, with only the active view visible. Inactive views stay alive; no suspend, background-security bypass or browser-identity spoof is used. WebView2 can throttle hidden pages, and WhatsApp can suppress notifications for a foreground chat. Sleep, network conditions and Windows Focus Assist also affect delivery; hidden/minimized/tray delivery requires real-message verification.

The tray menu offers Open, account selection, notifications, DND, Settings, Lock and Quit. Left click restores the window. **X genuinely exits by default.** Close-to-tray, minimize-to-tray, launch on Windows startup and start minimized are explicit settings and default off. Quit always uses controller closure and BrowserProcessExited acknowledgments; no forced browser termination is used. Instance and profile locks plus Tauri single-instance routing prevent simultaneous new-version profile access. Close older versions before use or upgrade.

## Attachments and permissions

Uploads use official WhatsApp attachment controls and WebView2's native file picker. Downloads use native WebView2 events, an optional save dialog, a configurable directory, progress and cancellation in **Settings → Downloads**. Staging files are finalized atomically without overwriting an existing destination; collisions receive numbered filenames. Filenames are sanitized for traversal and Windows reserved names. Downloads are never automatically executed, and WhatsApp receives no general filesystem IPC.

The credential-free native attachment fixture passed actual download byte-integrity and collision checks. Real image/document/video/audio upload/download, cancellation and voice-message compatibility remain separate manual checks.

Only the exact official WhatsApp HTTPS origin can request notifications, camera, microphone, clipboard read or autoplay through the host. Unknown origins and kinds are denied. A host prompt requires an explicit decision, supports remembering it for that account/origin and expires denied after one minute. Settings allow revocation; changing a permission reloads the account to stop active capture. Windows device/privacy controls remain authoritative. Voice/video calling is not claimed supported without verification.

## Local lock and languages

Configure a local password under **Privacy and Security**, then use the sidebar/tray Lock action or an inactivity timeout. The lock hides all native children, rejects account operations while locked and restores the previous account after unlocking. On restart, a configured lock starts locked. Passwords use Argon2id with OS-random salts; plaintext passwords are never stored. Unlock attempts are rate-limited.

This is a UI lock, not browser-profile encryption or protection from another Windows administrator. Browser pages and ongoing background activity can remain alive while locked. Accounts are initialized after the first unlock on a locked startup.

The production shell supports English, Simplified Chinese and Traditional Chinese, including desktop settings, permission prompts and lock controls. WhatsApp manages its own language. The original developer probe remains English. Legacy language preferences remain readable, with English fallback where a locale is unsupported.

Shortcuts work in the shell and focused native account views:

- Ctrl+Tab / Ctrl+Shift+Tab: next / previous account.
- Ctrl+1–9: select account.
- Ctrl+R: reload the active account.
- Ctrl+Comma: settings.

## Data and development

Data stays under `%LOCALAPPDATA%\com.appterisk.messenger`: application metadata in `appterisk.sqlite3`, new profiles in `accounts/<UUID>`, adopted profiles in `compatibility-profiles/<original UUID>`, metadata-only logs in `logs`, and retained synthetic fixtures in `diagnostic-runs`. SQLite schema v2 adds origin permissions; lock hashes and desktop preferences are application settings. Browser cookies, authentication tokens, encryption keys and messages are never placed in the application database.

Canonical paths enforce confinement; `dunce::simplified` supplies ordinary absolute paths to WebView2. Incognito is explicitly disabled. No startup, shutdown or upgrade browser-storage cleanup is performed. Only the local shell has command capabilities, and privileged handlers also verify caller label/origin. Remote-origin rejection is tested independently against the official WhatsApp origin.

Windows requires Node/npm, Rust stable MSVC, Visual Studio C++ tools/Windows SDK and WebView2 Evergreen. Wrappers initialize Cargo/MSVC from Git Bash or PowerShell. Close running development binaries before rebuilding.

```sh
npm ci
npm run tauri dev
npm run typecheck
npm run lint
npm test
npm run cargo -- fmt --manifest-path src-tauri/Cargo.toml --check
npm run cargo -- clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run cargo -- test --manifest-path src-tauri/Cargo.toml
npm run test:isolation
npm run test:manager
npm run test:desktop
npm run tauri build
npm run test:upgrade
```

The upgrade test refuses to downgrade an existing newer install and requires all Appterisk processes closed. `--refresh` verifies the same final target version without replacing initial upgrade evidence. None of these synthetic tests establish real WhatsApp delivery or authentication.

Use **Settings → Diagnostics** or launch with `--diagnostics` after quitting to access the preserved compatibility probe. Independent 0.1.2 native/minimal-Tauri/Edge controls remain available through existing scripts. See [architecture](docs/ARCHITECTURE.md), [release evidence](docs/RELEASE_0.3.0.md), [changelog](CHANGELOG.md) and [build setup](docs/BUILD_SETUP.md).

Independent and unofficial; not affiliated with WhatsApp or Meta.

## License and code signing policy

Project-owned source is available under the [MIT License](LICENSE). Dependencies, Microsoft WebView2 and remote provider websites retain their own terms; MIT does not relicense them.

See the [Code signing policy](CODE_SIGNING.md) and [privacy policy](PRIVACY.md). SignPath Foundation declined the free application for insufficient public reputation; no Windows publisher signing is claimed. A [Microsoft Store MSIX candidate](STORE_RELEASE.md) is now being prepared. Existing installers remain Authenticode-unsigned.
