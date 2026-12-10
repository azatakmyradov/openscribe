(() => {
  if (window.__openscribeCapture) return;
  window.__openscribeCapture = true;

  const SENSITIVE_NAME = /pass|secret|token|card|cvc|cvv|ssn|otp|pin\b|security/i;
  const SENSITIVE_AUTOCOMPLETE = /cc-|one-time-code|password/i;
  const INTERACTIVE =
    'a,button,input,select,textarea,summary,label,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=switch],[role=option],[role=radio],[onclick],[contenteditable=true]';
  const TEXTUAL = /^(text|email|search|tel|url|number|password|date|datetime-local|month|time|week)$/;

  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim().slice(0, 200);

  function labelText(el) {
    const aria = el.getAttribute('aria-label');
    if (aria) return aria;
    const root = el.getRootNode?.() || document;
    const byId = (id) => (root.getElementById ? root.getElementById(id) : root.querySelector?.(`#${CSS.escape(id)}`));
    const by = el.getAttribute('aria-labelledby');
    if (by) {
      const text = by
        .split(/\s+/)
        .map((id) => byId(id)?.innerText || '')
        .join(' ');
      if (clean(text)) return text;
    }
    if (el.id) {
      const lab = root.querySelector?.(`label[for="${CSS.escape(el.id)}"]`);
      if (lab) return ownText(lab);
    }
    const wrap = el.closest('label');
    if (wrap && wrap !== el) return ownText(wrap);
    return '';
  }

  function ownText(label) {
    const copy = label.cloneNode(true);
    copy.querySelectorAll('select,input,textarea,button,option').forEach((c) => c.remove());
    return copy.textContent;
  }

  function isSensitive(el) {
    const type = (el.getAttribute('type') || '').toLowerCase();
    if (type === 'password') return true;
    if (SENSITIVE_AUTOCOMPLETE.test(el.getAttribute('autocomplete') || '')) return true;
    return SENSITIVE_NAME.test(
      `${el.name || ''} ${el.id || ''} ${labelText(el)} ${el.getAttribute('placeholder') || ''}`,
    );
  }

  const EDITABLE = '[contenteditable]:not([contenteditable=false]),input,textarea,select';

  function readableText(el) {
    if (!el.querySelector?.(EDITABLE)) return el.innerText || el.value || '';
    const copy = el.cloneNode(true);
    copy.querySelectorAll(EDITABLE).forEach((c) => c.remove());
    return copy.textContent;
  }

  function target(el) {
    const tag = el.tagName.toLowerCase();
    const isField = tag === 'input' || tag === 'textarea' || tag === 'select';
    return {
      tag,
      role: el.getAttribute('role') || '',
      type: (el.getAttribute('type') || '').toLowerCase(),
      label: clean(labelText(el)),
      text: isField || el.isContentEditable ? '' : clean(readableText(el)),
      placeholder: clean(el.getAttribute('placeholder')),
      name: clean(el.getAttribute('name')),
      title: clean(el.getAttribute('title')),
      alt: clean(el.getAttribute('alt')),
      sensitive: isField && isSensitive(el),
    };
  }

  function box(el) {
    const r = el.getBoundingClientRect();
    return { x: r.left, y: r.top, w: r.width, h: r.height };
  }

  const visible = (r) =>
    r.width > 0 &&
    r.height > 0 &&
    r.bottom > 0 &&
    r.right > 0 &&
    r.top < window.innerHeight &&
    r.left < window.innerWidth;

  function* deep(root) {
    for (const el of root.querySelectorAll('*')) {
      yield el;
      if (el.shadowRoot) yield* deep(el.shadowRoot);
    }
  }

  const labelKey = (el) => {
    const t = target(el);
    return t.label || t.name || t.placeholder ? [t.tag, t.label, t.name, t.placeholder].join('\u001f') : null;
  };
  const idKey = (el, create = false) => {
    if (!el.dataset) return null;
    if (create) el.dataset.openscribeField ||= Math.random().toString(36).slice(2);
    return el.dataset.openscribeField ? `id\u001f${el.dataset.openscribeField}` : null;
  };
  const fieldKeys = (el, create = false) => [idKey(el, create), labelKey(el)].filter(Boolean);
  const editableRoot = (el) => el.isContentEditable && !el.parentElement?.isContentEditable;

  function masks(tainted = new Set(), doc = document, dx = 0, dy = 0, out = []) {
    const all = [...deep(doc)];
    for (const el of all.filter((e) => e.tagName === 'INPUT' || e.tagName === 'TEXTAREA' || editableRoot(e))) {
      const filled = editableRoot(el) ? clean(el.innerText) : el.value;
      if (!filled) continue;
      const sensitive = !editableRoot(el) && isSensitive(el);
      if (!sensitive && !fieldKeys(el).some((k) => tainted.has(k))) continue;
      const r = el.getBoundingClientRect();
      const at = {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
        width: r.width,
        height: r.height,
      };
      if (visible(at)) out.push({ x: at.left, y: at.top, w: at.width, h: at.height });
    }
    for (const frame of all.filter((e) => e.tagName === 'IFRAME' || e.tagName === 'FRAME')) {
      const r = frame.getBoundingClientRect();
      const at = {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
        width: r.width,
        height: r.height,
      };
      if (!visible(at)) continue;
      const scaled = Math.abs(r.width - frame.offsetWidth) > 1 || Math.abs(r.height - frame.offsetHeight) > 1;
      let inner = null;
      try {
        inner = frame.contentDocument;
      } catch {
        inner = null;
      }
      const style = getComputedStyle(frame);
      const padX = frame.clientLeft + (parseFloat(style.paddingLeft) || 0);
      const padY = frame.clientTop + (parseFloat(style.paddingTop) || 0);
      if (inner && !scaled) masks(tainted, inner, at.left + padX, at.top + padY, out);
      else out.push({ x: at.left, y: at.top, w: at.width, h: at.height });
    }
    return out;
  }

  const top = window === window.top;

  function post(event) {
    if (!event) return Promise.resolve();
    try {
      return chrome.runtime.sendMessage({ type: 'event', event }).catch(() => {});
    } catch {
      return Promise.resolve();
    }
  }

  function send(kind, el, extra = {}) {
    return post(eventFor(kind, el, extra));
  }

  function eventFor(kind, el, extra = {}) {
    const event = {
      kind,
      at: Date.now(),
      target: target(el),
      rect: box(el),
      viewport: { x: 0, y: 0, w: window.innerWidth, h: window.innerHeight },
      url: location.href,
      page_title: document.title,
      ...extra,
    };
    if (kind === 'input') event.fields = fieldKeys(el, true);
    if (!top) {
      delete event.rect;
      delete event.viewport;
      delete event.point;
      event.url = '';
    }
    return event;
  }

  const isTextField = (el) =>
    (el.tagName === 'INPUT' && TEXTUAL.test((el.getAttribute('type') || 'text').toLowerCase())) ||
    el.tagName === 'TEXTAREA' ||
    el.isContentEditable;
  const recordedOnChange = (el) => isTextField(el) || el.tagName === 'SELECT';
  const real = (e) => (e.composedPath ? e.composedPath()[0] : e.target);
  const editHost = (el) =>
    el instanceof HTMLElement && el.isContentEditable
      ? el.closest('[contenteditable]:not([contenteditable=false])') || el
      : null;

  let firstEdit = new WeakMap();
  let lastSent = new WeakMap();
  let focusValue = new WeakMap();
  let editing = new WeakMap();

  function reset() {
    firstEdit = new WeakMap();
    lastSent = new WeakMap();
    focusValue = new WeakMap();
    editing = new WeakMap();
    const active = deepActive();
    const host = editHost(active);
    if (host) editing.set(host, host.innerText);
    else if (active && isTextField(active)) focusValue.set(active, active.value);
  }
  const hooked = new WeakSet();
  const since = (el) => {
    const at = firstEdit.get(el);
    firstEdit.delete(el);
    return at;
  };

  function deepActive() {
    let a = document.activeElement;
    while (a?.shadowRoot?.activeElement) a = a.shadowRoot.activeElement;
    return a;
  }

  function pendingEdit(el) {
    const host = editHost(el);
    if (host) {
      const text = host.innerText;
      const changed = editing.has(host) && text !== editing.get(host);
      editing.set(host, text);
      const started = since(host);
      return changed && clean(text) ? eventFor('input', host, { value: clean(text), since: started }) : null;
    }
    if (!isTextField(el)) return null;
    const started = since(el);
    if (lastSent.get(el) === el.value) return null;
    if (focusValue.has(el) && focusValue.get(el) === el.value) return null;
    lastSent.set(el, el.value);
    return eventFor('input', el, { value: isSensitive(el) ? '' : clean(el.value), since: started });
  }

  let sending = Promise.resolve();

  function sendEdit(el) {
    const event = pendingEdit(el);
    if (!event) return sending;
    const posted = post(event);
    sending = sending.then(() => posted);
    return posted;
  }

  function pendingHere(before) {
    const active = deepActive();
    if (!active || active.tagName === 'IFRAME' || active.tagName === 'FRAME') return null;
    const started = firstEdit.get(editHost(active) || active);
    if (started === undefined || (before && started > before)) return null;
    return pendingEdit(active);
  }

  function onPointerDown(e) {
    if (!e.isTrusted || e.button !== 0) return;
    const start = real(e);
    const el = start.closest?.(INTERACTIVE) || start;
    if (!(el instanceof Element)) return;
    const active = deepActive();
    if (active && active !== start && !active.contains(start) && firstEdit.has(editHost(active) || active))
      sendEdit(active);
    if (recordedOnChange(el)) return;
    const toggle = el.tagName === 'INPUT' && /^(checkbox|radio)$/.test(el.type);
    const role = el.getAttribute('role');
    const extra = { point: { x: e.clientX, y: e.clientY } };
    if (toggle) extra.target_checked = !el.checked;
    else if (role === 'checkbox' || role === 'switch')
      extra.target_checked = el.getAttribute('aria-checked') !== 'true';
    const t = target(el);
    if ('target_checked' in extra) t.checked = extra.target_checked;
    delete extra.target_checked;
    send('click', el, { ...extra, target: t });
  }

  function onChange(e) {
    if (!e.isTrusted) return;
    const el = real(e);
    if (el.tagName === 'SELECT') send('select', el, { value: clean(el.selectedOptions[0]?.innerText || el.value) });
    else if (isTextField(el) && !editHost(el)) sendEdit(el);
  }

  function hook(node) {
    const root = node?.getRootNode?.();
    if (root instanceof ShadowRoot && !hooked.has(root)) {
      hooked.add(root);
      root.addEventListener('change', onChange, true);
      root.addEventListener('focusin', onFocusIn, true);
      root.addEventListener('focusout', onFocusOut, true);
    }
  }

  function onInput(e) {
    if (!e.isTrusted) return;
    const t = real(e);
    hook(t);
    const el = editHost(t) || t;
    lastSent.delete(el);
    if (!firstEdit.has(el)) firstEdit.set(el, Date.now());
  }

  function onFocusIn(e) {
    const t = real(e);
    hook(t);
    const host = editHost(t);
    if (host && !editing.has(host)) editing.set(host, host.innerText);
    else if (!host && isTextField(t) && !focusValue.has(t)) focusValue.set(t, t.value);
  }

  function onFocusOut(e) {
    if (!e.isTrusted) return;
    const t = real(e);
    const host = editHost(t);
    if (host) {
      if (editing.has(host)) sendEdit(host);
      editing.delete(host);
    } else if (isTextField(t)) {
      firstEdit.delete(t);
      focusValue.delete(t);
    }
  }

  function onKeyDown(e) {
    if (!e.isTrusted || e.key !== 'Enter' || e.isComposing) return;
    const el = real(e);
    if (el.tagName !== 'INPUT' || !isTextField(el)) return;
    if (firstEdit.has(el)) sendEdit(el);
    setTimeout(() => send('key', el, { key: 'Enter' }), 0);
  }

  for (const [type, fn] of [
    ['pointerdown', onPointerDown],
    ['input', onInput],
    ['change', onChange],
    ['focusin', onFocusIn],
    ['focusout', onFocusOut],
    ['keydown', onKeyDown],
  ]) {
    document.addEventListener(type, fn, true);
  }

  chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
    if (msg?.type === 'reset') {
      reset();
      reply({ ok: true });
      return;
    }
    if (msg?.type === 'flush') {
      sending.then(() => {
        const event = pendingHere(msg.before);
        reply({ events: event ? [event] : [] });
      });
      return true;
    }
    if (top && msg?.type === 'page')
      reply({
        masks: masks(new Set(msg.tainted || [])),
        viewport: { x: 0, y: 0, w: window.innerWidth, h: window.innerHeight },
      });
  });
  reset();
})();
