# Microsoft Store submission - 0.5.7

## Certification correction (30 November 2026)

The 27 November report identified an unreachable privacy policy and denied
`unvirtualizedResources`. The 0.5.7 candidate removes that capability and every
AppData/registry virtualization exclusion. Only `runFullTrust` remains.

- Developer website: https://appterisk-solution.github.io/appterisk-messenger/
- Privacy: https://appterisk-solution.github.io/appterisk-messenger/privacy/
- Support: https://github.com/Appterisk-Solution/appterisk-messenger/issues

## Package identity

- Store ID: `9NRZ58RTHSGZ`
- Package name: `AppteriskSolutionMSDNBHD.AppteriskMessenger`
- Publisher: `CN=836DCC0B-274C-4946-AD67-90F4ED2B574D`
- Publisher display name: Appterisk Solution (M) SDN BHD
- Package family: `AppteriskSolutionMSDNBHD.AppteriskMessenger_m5wmqj4hbrmm8`
- Windows 11 x64, build 22000 or later

These public identifiers must continue matching Partner Center.

## Storage policy

The Store binary obtains its own package family from `Package.Current.Id.FamilyName`
and its own `ApplicationDataManager.CreateForPackageFamily(...).LocalFolder`.
All account metadata, settings, logs and browser profiles live below
`LocalState/AppteriskMessenger`. The folder name and account UUIDs are stable across
normal launches and Store updates. There is no fallback to standalone data in a
shipping Store binary. Running it without package identity returns an install error.
Debug-only synthetic fixtures may use disposable unpackaged diagnostic roots.

The Store edition does not import, copy, remove or open standalone browser profiles.
Moving from standalone to Store requires adding/linking accounts in the Store edition.
Windows Reset or uninstall may remove package-local data. A sidebar account removal
continues to retain its browser profile inside that edition's data location.
Quit the standalone edition through tray > Quit before launching the Store edition.

## Store-specific behavior

- Microsoft Store manages application updates. External updater commands are rejected.
- Package identity supplies notification registration and protocol declarations;
  standalone registry registration is not rewritten by the Store build.
- The startup toggle remains unavailable pending packaged StartupTask implementation.
- Official provider pages never receive privileged Tauri IPC.
- WebView2 Evergreen is required; no separate Chromium runtime is bundled.

## Build and verification

```sh
npm ci
npm run build:store
```

The build uses `store-distribution`, `tauri.store.conf.json` and a separate Cargo
target directory. It produces `store-out/Appterisk-Messenger_0.5.7.0_x64.msix`.
MakeAppx validates schema/content. `verify-store.ps1` verifies identity, version,
architecture, payload hashes, an explicit file allowlist, that runFullTrust is the
only capability, and that no rejected virtualization configuration remains.
The adjacent JSON records actual checksums, source commit and acceptance limitations.
Existing artifacts are not overwritten silently. No signing keys, accounts, browser
profiles or private logs are included. Dependency notices are collected without
claiming a complete legal audit.

This unsigned artifact is intended for Partner Center upload. It is not a trusted
direct installer for friends. Microsoft signing follows successful certification.

## Reviewer notes

Appterisk is a Rust/Tauri Win32 desktop application hosting official provider sites
in independent native WebView2 profiles. runFullTrust is required for those desktop
controllers, window/tray, user-requested downloads and native notifications. It runs
at normal user integrity without administrator elevation. Remote provider pages have
no privileged IPC. The Store build uses Store updates and Windows-managed package-local
data; there are no virtualization exclusions or unvirtualizedResources capability.

No Appterisk account is required. Add an account and use the provider's official
sign-in with your own authorized provider identity. No user credentials or private
profiles are supplied to reviewers. Appterisk sells no goods; provider pages may offer
their own purchases. No unofficial messaging APIs or application backend are used.

## Acceptance limits

Verified on Windows on 30 November 2026: TypeScript, ESLint, 24 frontend tests,
30 Store-feature Rust tests, rustfmt, Store-feature Clippy with warnings denied,
production Store build, MakeAppx validation and package content checks passed.
Debug Store-feature fixtures passed five-account manager checks (seed, three
restarts, removal) and three-profile storage isolation over three restarts.
The manager fixture now waits for provider startup documents to settle before
its strict switch-without-reload assertions; earlier attempts failed when a
WhatsApp startup document was replaced. Shipping behavior was not changed by
that debug-only timing correction. GitHub Pages privacy URL returned HTTP 200
without authentication. These checks do not establish installed Store acceptance.

TypeScript, lint, Rust tests/Clippy and synthetic native tests must be recorded from
actual runs. Unpackaged synthetic fixtures do not prove packaged API/storage behavior.
The newly isolated Store root needs installed verification through a supported trusted
Store/testing route. Verify three independent real logins across three full restarts,
normal Store upgrades, resizing, downloads, notifications/click activation and tray.
Run WACK on an installed candidate and inspect its actual report. Do not install test
root certificates, disable Smart App Control, or enable Developer Mode to force this
unsigned candidate to install. Do not claim Microsoft approval based on MakeAppx.

Prior 0.5.0 test results did not establish installed MSIX or authentication acceptance;
the earlier rejected shared-profile storage design is superseded by this revision.

## References

- https://learn.microsoft.com/en-us/uwp/api/windows.management.core.applicationdatamanager.createforpackagefamily
- https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes
- https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/support-info#privacy-policy
