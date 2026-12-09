# OpenScribe Privacy Policy

_Last updated: December 9, 2026_

This policy covers the OpenScribe desktop app and the OpenScribe Capture browser extension.

## In short

Everything OpenScribe records stays on your computer. The extension sends what it records only
to the OpenScribe app running on the same computer. OpenScribe has no servers, accounts,
analytics or ads, and we don't sell or share your data with anyone.

## What the extension records

The extension records only while you are recording, and only in the tab where you pressed
**Start capture**. When you press **Stop** or close that tab, it stops.

While recording, it reads:

- **Page address and title** of the pages you visit in that tab.
- **What you click**: the element's label, visible text, role and attributes such as name,
  placeholder, title and alt text, and where it sits on the page.
- **What you type and choose**: text typed into fields and editors, and options picked in
  dropdowns, up to 200 characters per field. It never reads values from password fields or from
  fields that look like card numbers, security codes, one-time codes, PINs or other secrets.
- **When you press Enter** in a text field.
- **A screenshot** of the visible part of the tab for each step. Filled password and card fields
  are marked so OpenScribe covers them in the screenshot.

It doesn't read your browsing history, cookies, other tabs, or anything outside a recording.

## Where it goes

The extension sends what it records only to the OpenScribe app at `127.0.0.1` (your own
computer), on port 7457 or the port you choose. Every request carries a pairing token, and the
app refuses requests without it. The extension contacts no other server and loads no code from
the internet.

The extension keeps two things in your browser's extension storage:

- the pairing token and port, until you remove the extension, and
- the state of the current recording (which tab, how many steps), cleared when you stop.

## The desktop app

- Guides, screenshots and SOPs are stored in OpenScribe's library folder on your computer
  (`~/Library/Application Support/openscribe` on macOS, `%APPDATA%\openscribe` on Windows).
  Exports are saved where you choose.
- Desktop recording captures clicks, typing, shortcuts, the names of what you click (read through
  the operating system's accessibility features) and screenshots of your screen. It never reads
  password fields and ignores clicks in OpenScribe itself.
- **Reporting a bug** opens a pre-filled GitHub issue in your browser. Nothing is sent unless you
  submit it there yourself. The report includes basic diagnostics (app version, operating system,
  how many guides and SOPs you have), never the content of your guides.
- The app makes no other network requests.

## How your data is used

Data is used only to build your guides and SOPs. We don't sell it, transfer it to third parties,
use it for advertising, or use it to determine creditworthiness or for lending. OpenScribe's use
of information complies with the
[Chrome Web Store User Data Policy](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq),
including the Limited Use requirements.

## Deleting your data

Delete guides in the app, or delete the library folder to remove everything. Removing the
extension deletes its stored token and settings.

## Changes

If OpenScribe ever sends data off your computer, for example to share a guide by link, it will
happen only when you choose to share a specific guide, and this policy will be updated before
that feature ships.

## Contact

Questions about privacy: [privacy@akmyradov.app](mailto:privacy@akmyradov.app)
