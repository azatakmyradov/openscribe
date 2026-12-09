# OpenScribe Capture

The browser half of OpenScribe. It records clicks, typing and selections in one tab, screenshots
the page at each step, and sends them to the OpenScribe app on this computer
(`127.0.0.1:7457` by default). Nothing goes anywhere else.

## Install

1. Open `chrome://extensions` (Chrome, Edge, Brave and other Chromium browsers).
2. Turn on **Developer mode**, choose **Load unpacked**, and pick this `extension` folder.
3. In OpenScribe open **Settings → Browser extension**, copy the pairing token, and paste it into
   the extension's popup.

## Privacy

- Values typed into password, card, one-time-code and similarly named fields are never read.
- Requests carry the pairing token; the app refuses anything without it and sends no CORS
  headers, so web pages can't talk to it.
