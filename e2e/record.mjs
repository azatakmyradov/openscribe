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
const guides = () =>
  db()
    .prepare('SELECT doc FROM guides ORDER BY updated DESC')
    .all()
    .map((r) => JSON.parse(r.doc));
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
  await sleep(300);
  await app.click('#welcome', { delay: 120 });
  await sleep(700);
  await app.locator('#vault input[name=coupon]').fill('SAVE10');
  await app.frameLocator('iframe[title="Saved card"]').locator('button').click({ delay: 120 });
  await sleep(700);
  await app.click('button[type=submit]', { delay: 120 });
  await sleep(1500);
  await app.click('#settings');
  await sleep(700);
  await app.click('text=Billing');
  await sleep(700);
  await app.locator('#vault input[name=coupon]').fill('SAVE20');
  await sleep(300);

  const stopped = await tell({ type: 'stop' });
  assert.ok(!stopped.error, stopped.error);
  await sleep(500);

  const all = guides();
  assert.equal(all.length, before + 1, 'one new guide');
  const g = all.find((x) => x.id === started.rec.guideId);
  assert.ok(g, 'the recorded guide is in the library');
  const texts = g.steps.map((s) => s.text);
  console.log(`Guide “${g.title}” (recording: ${g.recording})`);
  for (const s of g.steps)
    console.log(
      `  - ${s.text}${s.image ? '  [screenshot]' : ''}${s.click ? `  click@${s.click.map((v) => v.toFixed(2))}` : ''}`,
    );
  assert.equal(g.recording, false);
  assert.deepEqual(texts, [
    `Go to **Acme Admin** (127.0.0.1:${site.address().port})`,
    'Click **Invite people**',
    'Type "sam@example.com" into **Email address**',
    'Select **Editor** from **Role**',
    'Enter your password into **Your admin password**',
    'Check **Send a welcome email**',
    'Type "SAVE10" into **Coupon**',
    'Click **Use this card**',
    'Click **Send invite**',
    'Click **Settings**',
    'Click **Billing**',
    'Type "SAVE20" into **Coupon**',
  ]);
  assert.ok(!JSON.stringify(g).includes('hunter2'), 'the password never reaches the app');
  const claimed = g.steps[6];
  const shots = g.steps.filter((s) => s !== claimed || s.image);
  assert.ok(
    g.steps.every((s) => s === claimed || s.image),
    'every step has a screenshot (an edit claimed by a click in another frame may have none)',
  );
  assert.deepEqual(
    g.steps.slice(0, 6).map((s) => s.redactions.length),
    [5, 5, 5, 5, 6, 6],
    'card fields (by autocomplete or by label) in the page, frames and a shadow root, the opaque frame and (once filled) the password field are masked',
  );
  assert.ok(
    shots.every((s) => s.redactions.length >= 5),
    'the frames stay masked after the form is submitted',
  );
  assert.ok(!/4111|5555|3782|4242/.test(JSON.stringify(g)), 'card numbers never reach the app');
  assert.ok(
    g.steps[7].image && !g.steps[7].click,
    'a click inside a frame keeps its screenshot without a guessed position',
  );
  assert.ok(g.steps[9].image, 'a click that changes the address in place keeps its screenshot');
  assert.ok(g.steps[10].image, 'a click on a #hash link keeps its screenshot');
  const last = g.steps[5];
  const pixels = await app.evaluate(
    async ({ b64, boxes }) => {
      const img = new Image();
      img.src = `data:image/jpeg;base64,${b64}`;
      await img.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: img.width, height: img.height });
      const ctx = canvas.getContext('2d');
      ctx.drawImage(img, 0, 0);
      return boxes.map((b) => [
        ...ctx.getImageData(Math.floor((b.x + b.w / 2) * img.width), Math.floor((b.y + b.h / 2) * img.height), 1, 1)
          .data,
      ]);
    },
    { b64: readFileSync(join(data, 'media', last.image)).toString('base64'), boxes: last.redactions },
  );
  assert.ok(
    pixels.every(([r, gr, b]) => r < 120 && gr < 120 && b < 130),
    `every mask is covered in the stored pixels: ${JSON.stringify(pixels)}`,
  );
  for (const s of shots) assert.ok(existsSync(join(data, 'media', s.image)), `${s.image} saved`);
  console.log(`media: ${g.steps.map((s) => s.image).join(' ')}`);
  console.log('e2e: ok');
} finally {
  await ctx.close();
  site.close();
}
