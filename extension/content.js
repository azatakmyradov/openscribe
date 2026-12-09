(() => {
  if (window.__openscribeCapture) return;
  window.__openscribeCapture = true;

  const SENSITIVE_NAME = /pass|secret|token|card|cvc|cvv|ssn|otp|pin\b|security/i;
  const SENSITIVE_AUTOCOMPLETE = /cc-|one-time-code|password/i;
  const INTERACTIVE = 'a,button,input,select,textarea,summary,label,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=switch],[role=option],[role=radio],[onclick],[contenteditable=true]';
  const TEXTUAL = /^(text|email|search|tel|url|number|password|date|datetime-local|month|time|week)$/;

  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim().slice(0, 200);

  function labelText(el) {
    const aria = el.getAttribute('aria-label');
    if (aria) return aria;
    const by = el.getAttribute('aria-labelledby');
    if (by) {
      const text = by.split(/\s+/).map((id) => document.getElementById(id)?.innerText || '').join(' ');
      if (clean(text)) return text;
    }
    if (el.id) {
      const lab = document.querySelector(`label[for="${CSS.escape(el.id)}"]`);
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
    return SENSITIVE_NAME.test(`${el.name || ''} ${el.id || ''}`);
  }

  function target(el) {
    const tag = el.tagName.toLowerCase();
    const isField = tag === 'input' || tag === 'textarea' || tag === 'select';
    return {
      tag,
      role: el.getAttribute('role') || '',
      type: (el.getAttribute('type') || '').toLowerCase(),
      label: clean(labelText(el)),
      text: isField || el.isContentEditable ? '' : clean(el.innerText || el.value || ''),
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

  const visible = (r) => r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < window.innerHeight && r.left < window.innerWidth;

  function* deep(root) {
    for (const el of root.querySelectorAll('*')) {
      yield el;
      if (el.shadowRoot) yield* deep(el.shadowRoot);
    }
  }

  const fieldKey = (el) => {
    const t = target(el);
    return t.label || t.name || t.placeholder ? [t.tag, t.label, t.name, t.placeholder].join('\u001f') : null;
  };
  const editableRoot = (el) => el.isContentEditable && !el.parentElement?.isContentEditable;

  function masks(tainted = new Set(), doc = document, dx = 0, dy = 0, out = []) {
    const all = [...deep(doc)];
    for (const el of all.filter((e) => e.tagName === 'INPUT' || e.tagName === 'TEXTAREA' || editableRoot(e))) {
      const filled = editableRoot(el) ? clean(el.innerText) : el.value;
      if (!filled) continue;
      const sensitive = !editableRoot(el) && isSensitive(el);
      if (!sensitive && !tainted.has(fieldKey(el))) continue;
      const r = el.getBoundingClientRect();
      const at = { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy, width: r.width, height: r.height };
      if (visible(at)) out.push({ x: at.left, y: at.top, w: at.width, h: at.height });
    }
    for (const frame of all.filter((e) => e.tagName === 'IFRAME' || e.tagName === 'FRAME')) {
      const r = frame.getBoundingClientRect();
      const at = { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy, width: r.width, height: r.height };
      if (!visible(at)) continue;
      const scaled = Math.abs(r.width - frame.offsetWidth) > 1 || Math.abs(r.height - frame.offsetHeight) > 1;
      let inner = null;
      try {
        inner = frame.contentDocument;
      } catch {
        inner = null;
      }
      if (inner && !scaled) masks(tainted, inner, at.left + frame.clientLeft, at.top + frame.clientTop, out);
      else out.push({ x: at.left, y: at.top, w: at.width, h: at.height });
    }
    return out;
  }

  const top = window === window.top;

  function send(kind, el, extra = {}) {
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
    if (!top) {
      delete event.rect;
      delete event.viewport;
      delete event.point;
      event.url = '';
    }
    try {
      chrome.runtime.sendMessage({ type: 'event', event });
    } catch {
      // The extension was reloaded; this page's listener is orphaned.
    }
  }

  const isTextField = (el) =>
    (el.tagName === 'INPUT' && TEXTUAL.test((el.getAttribute('type') || 'text').toLowerCase())) || el.tagName === 'TEXTAREA' || el.isContentEditable;
  const recordedOnChange = (el) => isTextField(el) || el.tagName === 'SELECT';

  document.addEventListener(
    'pointerdown',
    (e) => {
      if (!e.isTrusted || e.button !== 0) return;
      const el = e.target.closest?.(INTERACTIVE) || e.target;
      if (!(el instanceof Element)) return;
      if (recordedOnChange(el)) return;
      const toggle = el.tagName === 'INPUT' && /^(checkbox|radio)$/.test(el.type);
      const role = el.getAttribute('role');
      const extra = { point: { x: e.clientX, y: e.clientY } };
      if (toggle) extra.target_checked = !el.checked;
      else if (role === 'checkbox' || role === 'switch') extra.target_checked = el.getAttribute('aria-checked') !== 'true';
      const t = target(el);
      if ('target_checked' in extra) t.checked = extra.target_checked;
      delete extra.target_checked;
      send('click', el, { ...extra, target: t });
    },
    true,
  );

  const firstEdit = new WeakMap();
  const since = (el) => {
    const at = firstEdit.get(el);
    firstEdit.delete(el);
    return at;
  };

  document.addEventListener(
    'input',
    (e) => {
      if (!e.isTrusted) return;
      const el = editHost(e.target) || e.target;
      if (!firstEdit.has(el)) firstEdit.set(el, Date.now());
    },
    true,
  );

  document.addEventListener(
    'focusout',
    (e) => {
      if (isTextField(e.target) && !editHost(e.target)) firstEdit.delete(e.target);
    },
    true,
  );

  document.addEventListener(
    'change',
    (e) => {
      if (!e.isTrusted) return;
      const el = e.target;
      if (el.tagName === 'SELECT') {
        send('select', el, { value: clean(el.selectedOptions[0]?.innerText || el.value) });
      } else if (isTextField(el)) {
        send('input', el, { value: isSensitive(el) ? '' : clean(el.value), since: since(el) });
      }
    },
    true,
  );

  chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
    if (top && msg?.type === 'page') reply({ masks: masks(new Set(msg.tainted || [])), viewport: { x: 0, y: 0, w: window.innerWidth, h: window.innerHeight } });
  });

  const editing = new WeakMap();
  const editHost = (el) => (el instanceof HTMLElement && el.isContentEditable ? el.closest('[contenteditable]:not([contenteditable=false])') || el : null);

  document.addEventListener(
    'focusin',
    (e) => {
      const host = editHost(e.target);
      if (host && !editing.has(host)) editing.set(host, host.innerText);
    },
    true,
  );

  document.addEventListener(
    'focusout',
    (e) => {
      if (!e.isTrusted) return;
      const host = editHost(e.target);
      if (!host || !editing.has(host)) return;
      const before = editing.get(host);
      editing.delete(host);
      const started = since(host);
      if (host.innerText !== before && clean(host.innerText)) send('input', host, { value: clean(host.innerText), since: started });
    },
    true,
  );

  document.addEventListener(
    'keydown',
    (e) => {
      if (!e.isTrusted || e.key !== 'Enter' || e.isComposing) return;
      const el = e.target;
      if (el.tagName !== 'INPUT' || !isTextField(el)) return;
      // Let the field's change event go first, so "Type …" comes before "Press Enter".
      setTimeout(() => send('key', el, { key: 'Enter' }), 0);
    },
    true,
  );
})();
