# Changelog

## 0.5.15 - macOS default-browser links

- Route clicked external HTTP(S) links in account views to the system default browser, using public native WebKit navigation metadata.
- Handle immediate external redirects from provider-created blank windows and close those temporary windows after handoff.
- Preserve Wry navigation-response, loading, download and process-termination callbacks; background frames remain subject to the account navigation policy. Windows behavior is unchanged.

## 0.5.14 - official WhatsApp PDF renderer frames

- Permit the official WhatsApp document viewer and thumbnail routes on the exact HTTPS host webtp.whatsapp.net in Mac WhatsApp account views. Other providers, hosts, ports and routes remain denied.
- Support download blobs produced by that exact renderer origin for WhatsApp accounts, retaining native destination selection and transfer safeguards.
- Add an unlinked, generated-document-only check against the actual official renderer, including an old-policy blocked control.

## 0.5.13 - macOS embedded PDF previews

- Allow same-account-origin blob document navigation in the Mac account view so embedded PDF frames can load. Foreign-origin, opaque, credential-bearing, file and data document URLs remain denied.
- Keep the separate-window PDF download/preview fix from 0.5.12. Windows navigation policy is unchanged.

## 0.5.12 - macOS PDF attachment previews

- Fix blank service windows when a PDF response is marked as an attachment: save using the native download flow, then display the saved PDF in that same window.
- Keep direct and same-origin blob PDF previews working. Only the exact completed PDF path is allowed as a local navigation; shell IPC, foreign navigation and app-lock restrictions remain enforced.
- Save cancellation remains supported, and non-PDF attachments are saved without opening an external application.

## 0.5.11 - experimental macOS web calling support

- Add camera usage/entitlement alongside microphone support; both retain native website and macOS consent.
- Keep same-origin service pop-ups inside managed windows sharing the opener account’s verified native store. Deny foreign navigation, nested pop-ups and privileged IPC.
- Stop microphone/camera capture and close service windows on app lock, account removal and shutdown.
- Calling still depends on the official provider’s account rollout and WKWebView compatibility; real WhatsApp calls require owner verification.

## 0.5.10 - macOS microphone access

- Add the macOS microphone usage description and hardened-runtime audio-input entitlement.
- Replace blanket microphone denial with native WebKit consent for an unlocked account on its official service origin; retain camera/other permission denial.
- Stop native microphone capture when the app locks. Existing per-account microphone denials remain honored.
- App-managed Mac media permission controls and voice/video calling acceptance remain unavailable/pending. Windows permission handling is unchanged.

## 0.5.9 - macOS unread-activity notifications

- Add native macOS notification permission status, an explicit permission request and a labeled test notification in Settings.
- Show coalesced WhatsApp unread-activity banners when its validated unread count increases; suppress startup sync, duplicate titles, app DND, disabled accounts and application-lock activity.
- Route notification clicks to their original account while preserving the app lock, and clear obsolete alerts when accounts are disabled/removed or marked read.
- Alerts contain account activity only; message previews, unchanged unread-chat counts, Telegram/Discord events and delivery while the app is quit are unsupported. macOS notification settings and Focus still control presentation. Windows notification handling is unchanged.

## 0.5.8 - macOS downloads

- Enable native WKWebView attachment downloads with a macOS Save panel or configured Downloads folder.
- Stage transfers privately and finalize without overwriting existing files; show completed, cancelled, failed or interrupted status in Downloads settings.
- Preserve native provider sessions and blob handling; never reopen downloaded files automatically or grant filesystem IPC to providers.
- Mac byte progress and cancellation after transfer start remain unavailable in the pinned native download API. Cancel before starting in the Save panel. Windows download handling is unchanged.

## 0.5.7 - Microsoft Store certification corrections

- Removed the denied unvirtualizedResources capability and all AppData virtualization exclusions.
- Store accounts now use the current package's Windows-managed LocalState folder with stable independent profiles. Standalone profiles are untouched and are not imported.
- Added a public HTML privacy-policy page and clarified Store data retention and support information.
- Packaged installation, real sign-in persistence and Microsoft certification remain separate acceptance steps.

## 0.5.6 - Updated application logo

- Replaced desktop, tray, installer, Store and macOS icon assets with the supplied blue speech-bubble and orange-star artwork.
- Updated sidebar, About, lock/loading screens, diagnostics branding and favicon.

## 0.5.5 - Windows messaging links

- Added common WhatsApp and Telegram chat-link handling with an explicit account chooser and in-app paste entry.
- Registered Windows protocol-handler candidates without replacing the user's default apps; added Store protocol declarations.
- Added strict link validation, memory-only pending destinations, app-lock checks and native cold/warm routing regression coverage.
- External-browser handoff after Windows default selection and real authenticated chat resolution require manual verification.

## 0.5.4 - macOS WhatsApp linking

- Use a standard Safari-compatible identity without the Appterisk product suffix, configured before the first account request.
- Owner confirmed that scanning the QR opens chats and completes linking on macOS 27.2.1 arm64. Linked-session persistence across restarts remains pending.
- Extend native storage checks to nonextractable AES-GCM keys across restarts and add opt-in capability diagnostics that record only booleans and fixed error categories.

## 0.5.3 - macOS browser initialization

- Set WhatsApp's native compatibility identity in the WebView builder before the first navigation; verify the resulting native setting.
- Read the base identity from the trusted shell instead of starting each account on a local page and changing its identity afterward.
- Add first-request HTTP identity checks to the native fixture and require an actual QR canvas after a 30-second wait in the optional live provider check.
- A foreground reload restored the existing Personal account's QR screen through three full quits/reopens, but owner testing found that scanning the QR still fails with the Safari compatibility warning. WhatsApp linking remains unverified/failed; login-screen tests do not establish authentication support.

## 0.5.2 - experimental macOS support

- Added native macOS 14+ account views with persistent WKWebView stores keyed by account UUID and verified native storage isolation.
- Fixed account alignment using the shell's native safe-area inset and coordinate space; added resize regression checks.
- Added WhatsApp compatibility tokens using the installed Safari version while retaining the native WebKit identity and an Appterisk identifier, resolving the observed unsupported-Safari screen.
- Added Apple Silicon DMG packaging in GitHub Actions and synthetic storage checks through three full application restarts.
- Preserved Windows profile handling and updater feeds; disabled unsupported Mac updates, media permissions and managed downloads.
- Real provider authentication acceptance, Intel support and Apple notarization remain pending.

## 0.5.0 - experimental secure updater

- Official Tauri updater, signed-version verification, HTTPS GitHub channels and NSIS-only installation.
- Localized update settings, progress, cancellation, confirmation and automatic checks.
- Safe browser/metadata shutdown and profile-lock release before installer handoff; consistent metadata backups before existing forward migrations.
- Encrypted owner signing setup, public key only in source, protected release/manifest/signature workflows.
- Clear Remove account control with confirmation and profile retention.
- Authenticode, full installed-updater E2E and manual acceptance remain pending; no trusted stable release claimed.

## 0.4.0 - staged multi-platform validation

- Recorded user-confirmed Telegram and WhatsApp three-restart authentication; enabled experimental Discord with exact-origin policies and expanded native fixtures.
- Recorded user acceptance of v0.3.0 and created `v0.3.0-stable`.
- Added a shared native platform registry, origin-scoped navigation/permissions/notifications and an experimental Telegram WebK account option. Other providers remain unavailable pending validation.
- Transactional schema v3 preserves all WhatsApp metadata and browser profile identifiers; reserves future custom URL, color, grouping and enabled metadata.
- Added cross-origin manager fixtures and migration/registry/platform-selection tests. Full multi-platform release acceptance remains pending.

## 0.3.0 — 2026-11-24

- Preserved the verified 0.2.0 source at `d401ca5`, tag `v0.2.0-stable`, before implementation.
- Added native WebView2 notification interception and Windows toast submission with account routing, global/per-account preferences, DND, sound, hidden previews and duplicate-object prevention. No fake message notifications or JS Notification shim.
- Added provider-title unread indicators, aggregate tray activity and startup initialization of restored background accounts without switch reloads.
- Added a native tray menu, genuine default X exit, opt-in tray/minimized/startup behavior and explicit graceful Quit. Added next/previous-account shortcuts in shell and native views.
- Added native downloads with save dialogs, directory selection, progress, cancellation, safe filenames and atomic no-clobber collision handling. Uploads use native WebView2 file input.
- Added origin-scoped permission prompts, remembered decisions and revocation, plus a salted Argon2id local lock, failed-attempt rate limiting and inactivity timeout.
- Added actual English/Simplified Chinese/Traditional Chinese production-shell translations, desktop settings and permission/lock UI.
- Added SQLite migration v2 while preserving UUIDs, profile paths, account ordering/selection, adoption and existing authentication directories. Expanded remote-origin IPC and native lock/download regression coverage.
- Built unsigned x64 executable/NSIS/MSI packages; the NSIS upgrade preserved all 2,995 existing profile files during installation. Real message/media/authentication acceptance is recorded separately in RELEASE_0.3.0.md.

No signed installer, automatic updater, MSI upgrade, calling or cross-platform compatibility claim is made. Background delivery, notification clicks/unread updates and real attachment/voice behavior require actual user confirmation.

## 0.2.0 — 2026-11-24

- Replaced the default compatibility dashboard with a sidebar account manager, empty/loading/error states, account context actions and settings dialogs.
- Added Rust-side SQLite migrations and metadata-only account CRUD, ordering, permanent UUIDs, startup selection, icons and preferences.
- Added a centralized lazy native WebView manager: one isolated controller per initialized account, reuse without switch reloads, inactive hiding, logical-pixel resize and modal blocking.
- Added explicit in-place adoption of original compatibility profiles. Removal retains browser data and does not unlink WhatsApp.
- Preserved 0.1.2 ordinary Windows browser paths, canonical confinement, non-private profiles, native effective-path verification and graceful exit acknowledgment.
- Added process/profile locks, explicit application-command capabilities, actual remote-origin authorization tests, native focused-view accelerators and navigation-failure reporting.
- Preserved the original probe as an opt-in diagnostic mode with orderly restarts between modes.
- Added frontend, database and native manager regression coverage. Release evidence separates synthetic checks from manual authentication and installer verification.

Notifications, unread counts, background delivery and media support are not claimed verified. Language preferences are persisted; full shell localization is not included.

## 0.1.2

Fixed authentication persistence on the tested Windows runtime by converting canonical verbatim browser paths to ordinary absolute paths. Added native and minimal Tauri controls. User-confirmed three-restart tests passed in Edge, both controls and Appterisk; subsequent user confirmation covered three distinct accounts before 0.2.0 implementation.

## 0.1.1

Added metadata-only diagnostics, native persistent-profile verification and coordinated graceful shutdown. Real WhatsApp authentication still failed on this version.

## 0.1.0

Initial three-profile compatibility probe and synthetic isolation fixture.
