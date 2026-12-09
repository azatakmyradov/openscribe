# Chrome Web Store listing

Copy each section into the matching field of the Developer Dashboard.

## Store listing tab

**Name** (from `manifest.json`): OpenScribe Capture

**Summary** (from `manifest.json`, 132 characters max):
Record a workflow in your browser and turn it into a step-by-step guide in OpenScribe.

**Category:** Productivity → Workflow & Planning

**Language:** English

**Description:**

```
Do a task once in your browser. OpenScribe turns it into a step-by-step guide with screenshots.

OpenScribe Capture is the browser companion to the OpenScribe desktop app, which you need installed and running. The extension makes guides for web apps more precise: steps use the exact names of the buttons and fields you used, outlines show what you clicked, and every step records which page it happened on.

HOW IT WORKS
1. Install the OpenScribe desktop app and open it.
2. In OpenScribe, open Settings → Browser extension and copy the pairing token.
3. Click the OpenScribe Capture icon, paste the token and press Connect.
4. Open the page you want to document, press Start capture and do the task.
5. Press Stop. The guide opens in OpenScribe, where you can edit steps, blur parts of screenshots, add tips, and export to HTML or Markdown.

PRIVATE BY DESIGN
• Everything stays on your computer. The extension talks only to the OpenScribe app on 127.0.0.1. It contacts no other server.
• No accounts, analytics or ads.
• It records only the tab you choose, and only while you're recording.
• What you type into password fields, and into fields marked as card numbers, security codes or one-time codes, is left out of your guide, and those fields are covered in screenshots.

WHY IT ASKS TO "READ AND CHANGE ALL YOUR DATA ON ALL WEBSITES"
You choose which site to record, so the extension needs to be able to run on any site. It does nothing on a page until you press Start capture there.

Works in Chrome, Edge, Brave and other Chromium browsers.
```

**Graphics needed:**

- Icon 128×128: `extension/icons/128.png` (already in the package)
- At least one screenshot, 1280×800 (or 640×400). Suggested: the popup over a web app mid-recording, and the finished guide in OpenScribe.
- Small promo tile, 440×280

**Homepage URL:** https://openscribe.akmyradov.app (add a real download there before submitting; reviewers need it)

**Support URL:** mailto:privacy@akmyradov.app, or a dedicated support address

## Privacy tab

**Single purpose:**

```
Records the steps of a workflow the user performs in one browser tab (clicks, typed text and screenshots) and sends them to the OpenScribe desktop app on the same computer, which turns them into a step-by-step guide.
```

**Permission justifications:**

| Permission | Justification |
| --- | --- |
| `alarms` | While a recording runs, an alarm every 30 seconds tells the local OpenScribe app that the extension is recording the browser, so the desktop recorder doesn't record the same clicks twice. |
| `storage` | Saves the pairing token and port for the local OpenScribe app, and the state of the current recording (which tab, step count) so it survives the service worker restarting. |
| `scripting` | Injects the recorder script into the tab when the user presses Start capture, and again into new pages and frames as the user moves through the workflow. |
| `tabs` | Finds the active tab when recording starts, reads its URL and title for the first step, checks that the recorded tab is still in front and on the same page before taking a screenshot, captures the screenshot of the visible tab, and stops recording when the tab closes. |
| `webNavigation` | Lists the frames in the recorded tab so it can record steps inside iframes and inject the recorder into frames that load later, and identifies the current page so screenshots match the step they belong to. |
| Host permission `<all_urls>` | The user decides which site to record, so the recorder must be able to run and take screenshots on any site, including sites in iframes. It runs only in the tab the user starts recording in. It also lets the extension reach the OpenScribe app at http://127.0.0.1. |

**Remote code:** No, I am not using remote code. All scripts are in the package.

**Data usage.** Tick:

- [x] Web history: URLs and titles of pages visited in the recorded tab during a recording
- [x] User activity: clicks, typed text and key presses in the recorded tab during a recording
- [x] Website content: element text and screenshots of the recorded tab
- [x] Personally identifiable information: a recording can include a name, email address or
  other details the user types into a page
- [x] Personal communications: screenshots and recorded text can include emails, chats or other
  messages that are on screen in the recorded tab
- [x] Health information, Financial and payment information, Authentication information: a
  screenshot or a typed value can contain these if the user records a page that shows or asks
  for them (for example a username). Typed text in password and card fields is left out and
  those fields are covered in screenshots, but other fields and page content are recorded as
  they appear.

Leave Location unticked. The extension never reads the user's location (no geolocation API, no
IP lookup); an address shown on a page is covered by the PII box above.

Tick all three certifications:

- [x] I do not sell or transfer user data to third parties, outside of the approved use cases
- [x] I do not use or transfer user data for purposes that are unrelated to my item's single purpose
- [x] I do not use or transfer user data to determine creditworthiness or for lending purposes

**Privacy policy URL:** https://openscribe.akmyradov.app/privacy (built from `PRIVACY.md`; redeploy with `cd site && npm run deploy`)

## Test instructions (Distribution → Test instructions)

```
This extension works together with the OpenScribe desktop app (macOS and Windows), which must be running on the same computer.

1. Download and open OpenScribe from https://openscribe.akmyradov.app/#download.
2. In OpenScribe, open Settings → Browser extension and copy the pairing token.
3. Click the extension icon, paste the token and press Connect. The popup shows "Connected on port 7457".
4. Open any website, click the extension icon and press Start capture. The icon shows a REC badge.
5. Click a few links or buttons and type into a search box.
6. Open the popup and press "Stop and open in OpenScribe". The guide appears in the app, with screenshots of the steps.

No login is needed.
```
