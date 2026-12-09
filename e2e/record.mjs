// End-to-end capture: loads the extension into Chromium, pairs it with a running OpenScribe
// (whose library is in OPENSCRIBE_DATA), records a workflow on the demo site with real input,
// stops, and checks the guide OpenScribe saved.
//
//   OPENSCRIBE_DATA=/tmp/os-e2e ./target/debug/openscribe &   # the app, from the repo root
//   OPENSCRIBE_DATA=/tmp/os-e2e npm run e2e                    # from e2e/
//
// CHROMIUM=/path/to/chrome picks the browser; otherwise Playwright's own Chromium.
import { createServer } from 'node:http';
import { readFileSync, mkdtempSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DatabaseSync } from 'node:sqlite';
import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const here = dirname(fileURLToPath(import.meta.url));
const data = process.env.OPENSCRIBE_DATA;
assert.ok(data, 'set OPENSCRIBE_DATA to the running app’s library folder');
const db = () => new DatabaseSync(join(data, 'library.db'), { readOnly: true });
const setting = (key) => db().prepare('SELECT value FROM settings WHERE key = ?').get(key)?.value;
const guides = () => db().prepare('SELECT doc FROM guides ORDER BY updated DESC').all().map((r) => JSON.parse(r.doc));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const token = setting('token');
assert.ok(token, 'the app hasn’t written its pairing token yet; is it running?');
const port = Number(setting('port') || 7457);
const before = guides().length;

const page = readFileSync(join(here, 'site', 'index.html'));
const site = createServer((_, res) => res.writeHead(200, { 'Content-Type': 'text/html' }).end(page));
await new Promise((r) => site.listen(0, '127.0.0.1', r));
const siteUrl = `http://127.0.0.1:${site.address().port}/`;

const ext = join(here, '..', 'extension');
const ctx = await chromium.launchPersistentContext(mkdtempSync(join(tmpdir(), 'os-chrome-')), {
  headless: process.env.HEADED !== '1',
  channel: 'chromium',
  executablePath: process.env.CHROMIUM && existsSync(process.env.CHROMIUM) ? process.env.CHROMIUM : undefined,
  viewport: { width: 1280, height: 800 },
  args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
});
try {
  const sw = ctx.serviceWorkers()[0] || (await ctx.waitForEvent('serviceworker'));
  const extId = new URL(sw.url()).host;

  const app = await ctx.newPage();
  await app.goto(siteUrl);

  // The popup page talks to the recorder as the toolbar popup would.
  const popup = await ctx.newPage();
  await popup.goto(`chrome-extension://${extId}/popup.html`);
  const tell = (msg) => popup.evaluate((m) => chrome.runtime.sendMessage(m), msg);
  await tell({ type: 'save-settings', token, port });
  const status = await tell({ type: 'status' });
  assert.equal(status.connected, true, `extension can't reach the app: ${status.error}`);

  const [tab] = await popup.evaluate((u) => chrome.tabs.query({ url: u }), siteUrl);
  await app.bringToFront();
  const started = await tell({ type: 'start', tabId: tab.id });
  assert.ok(!started.error, started.error);
  await sleep(800);

  await app.click('#invite', { delay: 120 });
  await sleep(700);
  await app.fill('#email', 'sam@example.com');
  await app.press('#email', 'Tab');
  await sleep(700);
  // Keyboard, so the change is trusted, as a person's is (selectOption dispatches a synthetic one).
  await app.focus('#role');
  await app.keyboard.press('ArrowDown');
  await app.press('#role', 'Tab');
  await sleep(700);
  await app.fill('#pw', 'hunter2-secret');
  await app.press('#pw', 'Tab');
  await sleep(700);
  await app.click('#welcome', { delay: 120 });
  await sleep(700);
  await app.click('button[type=submit]', { delay: 120 });
  await sleep(1500);

  const stopped = await tell({ type: 'stop' });
  assert.ok(!stopped.error, stopped.error);
  await sleep(500);

  const all = guides();
  assert.equal(all.length, before + 1, 'one new guide');
  const g = all.find((x) => x.id === started.rec.guideId);
  assert.ok(g, 'the recorded guide is in the library');
  const texts = g.steps.map((s) => s.text);
  console.log(`Guide “${g.title}” (recording: ${g.recording})`);
  for (const s of g.steps) console.log(`  - ${s.text}${s.image ? '  [screenshot]' : ''}${s.click ? `  click@${s.click.map((v) => v.toFixed(2))}` : ''}`);
  assert.equal(g.recording, false);
  assert.deepEqual(texts, [
    `Go to **Acme Admin** (127.0.0.1:${site.address().port})`,
    'Click **Invite people**',
    'Type "sam@example.com" into **Email address**',
    'Select **Editor** from **Role**',
    'Enter your password into **Your admin password**',
    'Check **Send a welcome email**',
    'Click **Send invite**',
  ]);
  assert.ok(!JSON.stringify(g).includes('hunter2'), 'the password never reaches the app');
  assert.ok(g.steps.every((s) => s.image), 'every step has a screenshot');
  for (const s of g.steps) assert.ok(existsSync(join(data, 'media', s.image)), `${s.image} saved`);
  console.log(`media: ${g.steps.map((s) => s.image).join(' ')}`);
  console.log('e2e: ok');
} finally {
  await ctx.close();
  site.close();
}
