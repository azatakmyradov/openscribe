# OpenScribe Privacy Policy

_Last updated: December 9, 2026_

This policy covers the OpenScribe desktop app and the OpenScribe Capture browser extension.

## In short

Everything OpenScribe records stays on your computer. The extension sends what it records only
to the OpenScribe app running on the same computer. OpenScribe has no servers, accounts,
analytics or ads, and we don't sell or share your data with anyone.

## What the extension records

The extension records only in the tab where you pressed **Start capture**, and only until you
press **Stop** or close that tab. When you press **Stop**, it saves any text you were still typing
and finishes the guide. Its recorder stays loaded in that tab's pages until they are closed or
reloaded, but once the recording has finished, anything it picks up is thrown away, not saved or
sent.

While recording, it reads:

- **Page address and title** of the pages you visit in that tab.
- **What you click**: the element's label, visible text, role and attributes such as name,
  placeholder, title and alt text, and where it sits on the page.
- **What you type and choose**: text typed into fields and editors, and options picked in
  dropdowns, up to 200 characters per field. What you type into password fields, and into fields
  whose name, label or autofill hint marks them as a card number, security code, one-time code,
  PIN or other secret, is left out of the step. Text in rich-text editors and the option you pick
  in a dropdown are recorded as they appear.
- **When you press Enter** in a text field.
- **A screenshot** of the visible part of the tab for most steps. A step gets no screenshot if you
  switch tabs or the page changes before it is taken. Filled password fields, fields marked as
  card numbers or other secrets, and fields whose typed text was recorded are covered in the
  screenshot, as are embedded frames the extension can't look inside. Anything else visible on
  the page appears as it is.

It doesn't read your browsing history, cookies or other tabs.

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
- **Report an issue** saves a report inside the app. Nothing leaves your computer until you press
  **Send to GitHub** on a report. That opens a new GitHub issue in your browser with the report's
  title, details and diagnostics (app version, operating system, the screen you were on, how many
  guides and SOPs you have) already filled in, so GitHub receives them as the page opens. The issue
  is published only if you submit it. Diagnostics never include the content of your guides.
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
