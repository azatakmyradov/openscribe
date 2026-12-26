<img src="assets/icon.svg" width="64" height="64" alt="">

# OpenScribe

Record a workflow once, in any app, and get a step-by-step guide with screenshots. Turn
guides into SOPs with owners, review cycles and version history, and report bugs or ideas from
anywhere in the app. Everything stays on your computer.

Installers target **Apple Silicon Macs and Windows x64**. See the [release checklist](docs/release.md) for packaging and publication.

## How it fits together

```
desktop capture (openscribe-native) ─────────────────────────────┐
 input hooks, UI Automation / Accessibility, screenshots         ▼
                                                            desktop app
Chrome extension ──HTTP (127.0.0.1, pairing token)──▶ capture server ──▶ library, editor,
 page text, URLs, element outlines                   (openscribe-core)    SOPs, export
```

- **`crates/openscribe-native`** records clicks, typing and shortcuts in any app. It names what
  you clicked with UI Automation (Windows) or the Accessibility API (macOS) and screenshots the
  monitor. One `Recorder` interface hides the platform code. Password fields are never read,
  and clicks in OpenScribe itself are skipped.
- **`extension/`** is an optional Chrome MV3 extension for web apps. It adds page text, URLs and
  exact element outlines. While it records, desktop capture leaves browser clicks to it, and
  its steps join the desktop recording.
- Both feed the same steps, so the editor, SOPs and exports don't care where a step came from.
- **`crates/openscribe-core`** holds the model, the SQLite store with content-addressed media,
  the capture server, step descriptions, SOP versioning, search, feedback and PDF, Word,
  HTML and Markdown export. It has no UI dependencies.
- **`app/`** is the desktop app, built on [Rune](https://github.com/anomalyco/rune) and
  `rune-kit`. It holds the guide editor (redaction, tips, alerts, reordering, screenshot import),
  the SOP builder (templates, sections, procedures made of guides, review workflow), the feedback
  inbox (sends prefilled GitHub issues) and settings.

## Features

- Desktop capture in any app with click highlights and target outlines; start, pause and stop
  from the sidebar or with global shortcuts. Browser capture through the extension, and
  drag-and-drop screenshot import.
- On macOS the app checks Accessibility and Screen Recording access, explains why it needs
  each, and opens the right System Settings pane.
- Redaction: drag over a screenshot to cover it, in the app and in exports. Filled password
  and card fields are covered automatically in browser screenshots.
- SOPs from templates (standard, quick, onboarding) with document ID, owner, department, review
  cycle, status (draft → in review → approved → archived) and automatic version history.
- Export guides and SOPs as a PDF (A4, with page numbers and a bookmark for each section), a
  Word document that uses Word's own heading styles, a self-contained HTML page, or Markdown with
  an image folder, or copy the steps as text. PDFs embed [Inter](crates/openscribe-core/assets/fonts)
  (SIL Open Font License) and fall back to system fonts for other scripts.
- In-app reporting (<kbd>⇧⌘F</kbd> on macOS, <kbd>Ctrl+Shift+F</kbd> on Windows) with optional
  diagnostics, stored locally and sent to GitHub as a prefilled issue when you choose.

## Run it

```sh
cargo run -p openscribe --release
```

Press **Record a workflow**, do the task, then press **Stop**. For richer steps in web apps,
also install the extension (see [extension/README.md](extension/README.md)) and paste the pairing
token from **Settings → Browser extension** into its popup.

| | macOS | Windows |
| --- | --- | --- |
| Library | `~/Library/Application Support/openscribe` | `%APPDATA%\openscribe` |
| Exports | `~/Documents/OpenScribe` | `%USERPROFILE%\Documents\OpenScribe` |
| New guide | <kbd>⌘N</kbd> | <kbd>Ctrl+N</kbd> |
| Back | <kbd>⌘[</kbd> | <kbd>Alt+←</kbd> |
| Start or stop recording (global) | <kbd>⌥⌘R</kbd> | <kbd>Ctrl+Alt+R</kbd> |
| Pause or resume recording (global) | <kbd>⌥⌘P</kbd> | <kbd>Ctrl+Alt+P</kbd> |

Set `OPENSCRIBE_DATA` to use another library folder.

## Test

```sh
cargo test --workspace
```

Rust is formatted with rustfmt and the extension, site and e2e code with Prettier. `npm install`
at the repo root installs a pre-commit hook that formats staged files; `npm run format` formats
everything and `npm run format:check` checks it, as CI does.

The end-to-end test drives Chromium through the real extension against a running app:

```sh
OPENSCRIBE_DATA=/tmp/os-e2e cargo run -p openscribe &
cd e2e && npm ci && OPENSCRIBE_DATA=/tmp/os-e2e npm run e2e
```

UI snapshots come from Rune's headless renderer, for example
`cargo run -p openscribe -- --scene sop --snap sop.png --theme dark`. Scenes: home, guides,
guide, redact, sops, sop, feedback, report, new-sop, connect, settings, recording, permissions, empty.
