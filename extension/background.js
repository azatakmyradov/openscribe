// The recorder. It keeps one recording at a time, screenshots the tab when something happens,
// and sends each step to the OpenScribe app on this computer.

const DEFAULTS = { port: 7457, token: '' };
// Chrome allows two captureVisibleTab calls a second.
const SHOT_GAP_MS = 550;

async function settings() {
  return { ...DEFAULTS, ...(await chrome.storage.local.get(['port', 'token'])) };
}

async function recording() {
  return (await chrome.storage.session.get('rec')).rec || null;
}

async function setRecording(rec) {
  if (rec) await chrome.storage.session.set({ rec });
  else await chrome.storage.session.remove('rec');
  await chrome.action.setBadgeText({ text: rec ? 'REC' : '' });
  if (rec) await chrome.action.setBadgeBackgroundColor({ color: '#e5484d' });
}

async function api(path, body) {
  const { port, token } = await settings();
  const res = await fetch(`http://127.0.0.1:${port}${path}`, {
    method: body === undefined ? 'GET' : 'POST',
    headers: { 'Content-Type': 'application/json', 'X-OpenScribe-Token': token },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(json.error || `OpenScribe answered ${res.status}`);
  return json;
}

let queue = Promise.resolve();
let lastShot = 0;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function enqueue(job) {
  queue = queue.then(job).catch((e) => console.warn('OpenScribe:', e));
  return queue;
}

async function screenshot(windowId) {
  const wait = lastShot + SHOT_GAP_MS - Date.now();
  if (wait > 0) await sleep(wait);
  lastShot = Date.now();
  try {
    return await chrome.tabs.captureVisibleTab(windowId, { format: 'jpeg', quality: 88 });
  } catch (e) {
    console.warn('OpenScribe: no screenshot', e);
    return null;
  }
}

async function inject(tabId) {
  try {
    await chrome.scripting.executeScript({ target: { tabId }, files: ['content.js'] });
  } catch (e) {
    console.warn('OpenScribe: cannot record this page', e);
  }
}

async function sendStep(rec, event, windowId) {
  // captureVisibleTab shows whatever tab is in front; only the recorded one may be captured.
  const tab = await chrome.tabs.get(rec.tabId).catch(() => null);
  const shot = tab?.active && tab.windowId === windowId ? await screenshot(windowId) : null;
  await api(`/v1/sessions/${rec.guideId}/steps`, { ...event, screenshot: shot || undefined });
  const now = await recording();
  if (now && now.guideId === rec.guideId) {
    now.steps += 1;
    await setRecording(now);
  }
}

async function start(tabId) {
  if (await recording()) throw new Error('Already recording');
  const tab = tabId ? await chrome.tabs.get(tabId) : (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0];
  if (!tab || !/^https?:|^file:/.test(tab.url || '')) throw new Error('Open the web page you want to record first');
  const { guide_id } = await api('/v1/sessions', { url: tab.url, page_title: tab.title });
  const rec = { guideId: guide_id, tabId: tab.id, windowId: tab.windowId, steps: 0 };
  await setRecording(rec);
  await inject(tab.id);
  enqueue(() => sendStep(rec, { kind: 'navigate', url: tab.url, page_title: tab.title }, tab.windowId));
  return rec;
}

async function stop() {
  const rec = await recording();
  if (!rec) return null;
  await queue;
  await setRecording(null);
  await api(`/v1/sessions/${rec.guideId}/finish`, {});
  return rec;
}

chrome.tabs.onUpdated.addListener(async (tabId, info) => {
  const rec = await recording();
  if (rec && rec.tabId === tabId && info.status === 'complete') await inject(tabId);
});

chrome.tabs.onRemoved.addListener(async (tabId) => {
  const rec = await recording();
  if (rec && rec.tabId === tabId) await stop().catch(() => setRecording(null));
});

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  const run = async () => {
    switch (msg.type) {
      case 'event': {
        const rec = await recording();
        if (!rec || sender.tab?.id !== rec.tabId) return { ok: false };
        enqueue(() => sendStep(rec, msg.event, sender.tab.windowId));
        return { ok: true };
      }
      case 'status': {
        const s = await settings();
        let connected = false;
        let error = '';
        try {
          await api('/v1/ping');
          connected = true;
        } catch (e) {
          error = e.message.includes('fetch') ? 'OpenScribe isn’t running' : e.message;
        }
        return { rec: await recording(), port: s.port, paired: !!s.token, connected, error };
      }
      case 'save-settings':
        await chrome.storage.local.set({ port: Number(msg.port) || DEFAULTS.port, token: String(msg.token || '').trim() });
        return { ok: true };
      case 'start':
        return { rec: await start(msg.tabId) };
      case 'stop':
        return { rec: await stop() };
      default:
        return { ok: false };
    }
  };
  run().then(reply, (e) => reply({ error: e.message }));
  return true;
});
