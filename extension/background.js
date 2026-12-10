const DEFAULTS = { port: 7457, token: '' };
// Chrome allows two captureVisibleTab calls a second.
const SHOT_GAP_MS = 550;
const STALE_MS = 1500;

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
  if (!res.ok)
    throw Object.assign(new Error(json.error || `OpenScribe answered ${res.status}`), { status: res.status });
  return json;
}

let queue = Promise.resolve();
let lastShot = 0;
const held = new Set();
const CROSS_FRAME_MS = 150;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let state = Promise.resolve();
let covers = Promise.resolve();

function update(guideId, change) {
  const run = state.then(async () => {
    const rec = await recording();
    if (rec && rec.guideId === guideId) await setRecording(change(rec));
  });
  state = run.catch((e) => console.warn('OpenScribe:', e));
  return run;
}

async function failed(rec, e) {
  console.warn('OpenScribe:', e);
  await update(rec.guideId, (r) => (e.status === 404 ? null : { ...r, failed: (r.failed || 0) + 1 }));
}

function enqueue(rec, job) {
  queue = queue.then(job).catch((e) => failed(rec, e));
  return queue;
}

const topDocument = async (tabId) =>
  (await chrome.webNavigation.getFrame({ tabId, frameId: 0 }).catch(() => null))?.documentId;

async function frontmost(rec, windowId, url, doc) {
  const tab = await chrome.tabs.get(rec.tabId).catch(() => null);
  const samePage = doc ? (await topDocument(rec.tabId)) === doc : !url || tab?.url === url;
  return !!tab?.active && tab.windowId === windowId && samePage;
}

const pageMasks = async (tabId) => {
  const rec = await recording();
  return chrome.tabs
    .sendMessage(tabId, { type: 'page', tainted: rec?.tainted || [] }, { frameId: 0 })
    .catch(() => null);
};

const fieldKey = (t = {}) =>
  t.label || t.name || t.placeholder ? [t.tag, t.label, t.name, t.placeholder].join('\u001f') : null;

async function screenshot(rec, windowId, at, url, doc) {
  const wait = lastShot + SHOT_GAP_MS - Date.now();
  if (wait > 0) await sleep(wait);
  if (Date.now() - at > STALE_MS || !(await frontmost(rec, windowId, url, doc))) return null;
  const before = await pageMasks(rec.tabId);
  if (!before?.masks) return null;
  lastShot = Date.now();
  try {
    const shot = await chrome.tabs.captureVisibleTab(windowId, { format: 'jpeg', quality: 88 });
    const end = Date.now();
    const after = await pageMasks(rec.tabId);
    if (!after?.masks || !(await frontmost(rec, windowId, url, doc))) return null;
    const masks = [...new Map([...before.masks, ...after.masks].map((m) => [JSON.stringify(m), m])).values()];
    return { data: shot, start: lastShot, end, masks, viewport: after.viewport };
  } catch (e) {
    console.warn('OpenScribe: no screenshot', e);
    return null;
  }
}

async function inject(tabId) {
  await chrome.scripting.executeScript({ target: { tabId, allFrames: true }, files: ['content.js'] });
}

async function pendingEdits(tabId, skipFrame, before) {
  const frames = ((await chrome.webNavigation.getAllFrames({ tabId }).catch(() => null)) || [{ frameId: 0 }]).filter(
    (f) => f.frameId !== skipFrame,
  );
  const replies = await Promise.all(
    frames.map(({ frameId }) =>
      chrome.tabs.sendMessage(tabId, { type: 'flush', before }, { frameId }).catch(() => null),
    ),
  );
  return replies.flatMap((r) => r?.events || []);
}

async function claimEdits(rec, event, windowId, frameId) {
  const clickAt = event.at || Date.now();
  const frames = (await chrome.webNavigation.getAllFrames({ tabId: rec.tabId }).catch(() => null)) || [];
  const edits = [];
  if (frames.length > 1) {
    const wait = clickAt + CROSS_FRAME_MS - Date.now();
    if (wait > 0) await sleep(wait);
    for (const edit of await pendingEdits(rec.tabId, frameId, clickAt)) edits.push([edit, undefined]);
  }
  for (const item of [...held]) {
    const editAt = item.event.since ?? item.event.at ?? 0;
    if (item.frameId === frameId || editAt > clickAt) continue;
    held.delete(item);
    edits.push([item.event, item.frameId]);
  }
  let tainted = false;
  for (const [edit, from] of edits) {
    try {
      const saved = await sendStep(rec, edit, windowId, from, { noShot: true });
      tainted ||= !!saved?.taint;
    } catch (e) {
      tainted = true;
      await failed(rec, e);
    }
  }
  return { count: edits.length, tainted };
}

async function sendStep(rec, event, windowId, frameId, { noShot = false } = {}) {
  const { at = Date.now(), doc, ...step } = event;
  let shot = noShot ? null : await screenshot(rec, windowId, at, step.url, doc);
  if (event.kind === 'click') {
    const claimed = await claimEdits(rec, event, windowId, frameId);
    if (claimed.tainted) shot = null;
    else if (claimed.count && shot) {
      const later = await pageMasks(rec.tabId);
      const seen = new Set(shot.masks.map((m) => JSON.stringify(m)));
      for (const m of later?.masks || []) if (!seen.has(JSON.stringify(m))) shot.masks.push(m);
    }
  }
  const body = {
    ...step,
    at,
    screenshot: shot?.data,
    shot_start: shot?.start,
    shot_end: shot?.end,
    masks: shot ? shot.masks : [],
  };
  if (shot && step.viewport && (step.viewport.w !== shot.viewport.w || step.viewport.h !== shot.viewport.h)) {
    body.point = undefined;
    body.rect = undefined;
  }
  if (shot) body.viewport = shot.viewport;
  const saved = await api(`/v1/sessions/${rec.guideId}/steps`, body);
  const keys = saved.taint ? [...(step.fields || []), fieldKey(step.target)].filter(Boolean) : [];
  if (keys.length) await update(rec.guideId, (r) => ({ ...r, tainted: [...new Set([...(r.tainted || []), ...keys])] }));
  if (!saved.paused) await update(rec.guideId, (r) => ({ ...r, steps: r.steps + 1 }));
  return saved;
}

async function start(tabId) {
  if (await recording()) throw new Error('Already recording');
  const tab = tabId
    ? await chrome.tabs.get(tabId)
    : (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0];
  if (!tab || !/^https?:|^file:/.test(tab.url || '')) throw new Error('Open the web page you want to record first');
  try {
    await inject(tab.id);
    await chrome.tabs.sendMessage(tab.id, { type: 'reset' }).catch(() => {});
  } catch {
    throw new Error(
      tab.url.startsWith('file:')
        ? 'Allow access to file URLs for OpenScribe in chrome://extensions first'
        : 'Chrome doesn’t allow recording this page',
    );
  }
  const { guide_id, tainted = [] } = await api('/v1/sessions', { url: tab.url, page_title: tab.title });
  held.clear();
  const rec = {
    guideId: guide_id,
    tabId: tab.id,
    windowId: tab.windowId,
    steps: 0,
    failed: 0,
    injected: true,
    tainted,
  };
  await setRecording(rec);
  const doc = await topDocument(tab.id);
  enqueue(rec, () => sendStep(rec, { kind: 'navigate', url: tab.url, page_title: tab.title, doc }, tab.windowId));
  await chrome.alarms.create('cover', { periodInMinutes: 0.5 });
  return rec;
}

async function postCover() {
  await state;
  const rec = await recording();
  if (!rec) return;
  const tab = await chrome.tabs.get(rec.tabId).catch(() => null);
  const win = await chrome.windows.get(rec.windowId).catch(() => null);
  try {
    await api(`/v1/sessions/${rec.guideId}/cover`, { covering: !!rec.injected && !!tab?.active && !!win?.focused });
  } catch (e) {
    if (e.status === 404) await update(rec.guideId, () => null);
  }
}

function refreshCover() {
  covers = covers.then(postCover).catch((e) => console.warn('OpenScribe:', e));
  return covers;
}

async function stop() {
  const rec = await recording();
  if (!rec) return null;
  const edits = await pendingEdits(rec.tabId);
  for (const edit of edits) enqueue(rec, () => sendStep(rec, edit, rec.windowId));
  await queue;
  await state;
  const done = (await recording()) || rec;
  try {
    await api(`/v1/sessions/${rec.guideId}/finish`, {});
  } catch (e) {
    if (e.status !== 404)
      throw new Error(`Couldn’t reach OpenScribe to finish the guide (${e.message}). Press Stop again once it’s open.`);
  }
  await update(rec.guideId, () => null);
  await chrome.alarms.clear('cover');
  return done;
}

async function setInjected(guideId, injected) {
  await update(guideId, (r) => ({ ...r, injected }));
  await refreshCover();
}

chrome.tabs.onUpdated.addListener(async (tabId, info) => {
  const rec = await recording();
  if (!rec || rec.tabId !== tabId) return;
  if (info.status === 'loading') await setInjected(rec.guideId, false);
  if (info.status === 'complete') {
    const before = await chrome.tabs.get(tabId).catch(() => null);
    const ok = await inject(tabId).then(
      () => true,
      (e) => console.warn('OpenScribe: cannot record this page', e),
    );
    const now = await chrome.tabs.get(tabId).catch(() => null);
    if (ok && now?.status === 'complete' && now.url === before?.url) await setInjected(rec.guideId, true);
  }
});

chrome.webNavigation.onCompleted.addListener(async ({ tabId, frameId }) => {
  const rec = await recording();
  if (!rec || rec.tabId !== tabId || frameId === 0) return;
  await chrome.scripting
    .executeScript({ target: { tabId, frameIds: [frameId] }, files: ['content.js'] })
    .catch(() => {});
});

chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === 'cover') refreshCover();
});
chrome.tabs.onActivated.addListener(() => refreshCover());
chrome.windows.onFocusChanged.addListener(() => refreshCover());

chrome.tabs.onRemoved.addListener(async (tabId) => {
  const rec = await recording();
  if (rec && rec.tabId === tabId) await stop().catch((e) => console.warn('OpenScribe:', e));
});

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  const run = async () => {
    switch (msg.type) {
      case 'event': {
        const rec = await recording();
        if (!rec || sender.tab?.id !== rec.tabId) return { ok: false };
        msg.event.doc = (sender.frameId === 0 && sender.documentId) || (await topDocument(sender.tab.id));
        if (msg.event.kind === 'input') {
          const item = { event: msg.event, frameId: sender.frameId };
          held.add(item);
          enqueue(rec, () =>
            held.delete(item) ? sendStep(rec, msg.event, sender.tab.windowId, sender.frameId) : null,
          );
        } else {
          enqueue(rec, () => sendStep(rec, msg.event, sender.tab.windowId, sender.frameId));
        }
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
        await chrome.storage.local.set({
          port: Number(msg.port) || DEFAULTS.port,
          token: String(msg.token || '').trim(),
        });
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
