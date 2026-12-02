# Windows 2.6.2 validation

30 automated tests passed and 3 were skipped. Separate interactive tests used licensed PPT and EXE + DLL packages. Each foreground protected window was excluded in 24 of 24 FFmpeg GDI desktop capture samples. [Test details and limits](docs/Windows-2.6.2.md).

# Windows 2.6.0 current validation

[本次发布验证 / Release validation](docs/Windows-2.6.0-validation.md). 29 passed, 3 ignored; real EXE + DLL licensing and cleanup passed.

## Historical records

# Windows 2.5.2 current validation

See [2.5.2 PowerPoint and cleanup](docs/Windows-2.5.2-validation.md) and [2.5.1 background packaging/UI](docs/Windows-2.5.1-validation.md). Historical checks below describe earlier builds, not an assertion that old preview-based scripts still match the current UI.

# Windows 2.5.0 · Validation / 验证范围

Updated: 2026-10-20 (Asia/Shanghai).

- Default Rust suite: 23 passed, 1 native desktop fixture test ignored.
- Actual Windows UI: header language button, attached window icon, 12 controls in minimum/normal/large windows with no clipping or overlaps.
- Nested modal painting, minimize/restore and 60 resize/language cycles passed; GDI count remained stable.
- Chinese/English input preservation, synthetic encrypted text/video preview, device/setup/recipient entry points passed.
- Custom import window: GUI 5-minute/30-day LIC issuance/import, cancellation without output, remembered settings and CLI 2-hour window passed.
- Actual synthetic packaged MP4: three loops in one PID, hidden full-screen controls, pause/resume, seek and fresh-process startup authorization recovery passed. No actual reboot or logoff.
- Parsed the production Packager/DeviceTool/Setup PE resources: all seven ICO payload sizes match the source icon, and the common-controls manifest is present.
- Gemini independently executed the Windows unit, identity/layout, repaint, language/preview and PE-resource commands; all returned code 0. Codex inspected the screenshots and ran the custom-window/media checks.

Screenshots in this revision show a test build with a synthetic unlocked issuer/package; they contain no real hardware data or issuer material. Production binaries are separately built without watchdog-test-mode. Windows artwork remains a full-window library background plus the new lock-holding mascot, with provenance in docs/.

Not revalidated: mixed-monitor DPI, all Windows themes/versions, all codecs, full PowerPoint animation fidelity, real login/reboot and long-running kiosk behavior. The existing Windows startup policy is retained; Ubuntu has no startup registration.

## Reproduce

Build `cargo build --locked --features watchdog-test-mode`, then run `build/identity-ui-test.ps1`, `build/paint-ui-test.ps1 -Version 2.5.0`, `build/ui-test.ps1 -SkipBuild`, `build/window-ui-test.ps1`, and `python build/check-icons.py`. GUI scripts must run sequentially on an interactive desktop. Use `build/video-e2e.ps1 -Formats mp4` with a short synthetic `work/sample.mp4`; do not automate real reboot/logoff.

Historical 2.3–2.4 tests remain available in their release tags. Do not treat those full container/Office checks as rerun by this UI-only update.
