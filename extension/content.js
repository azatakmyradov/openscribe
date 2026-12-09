// Runs in the page being recorded. It watches clicks, typing and selections, and tells the
// extension what happened and on what element. It never reads what is typed into password,
// card or one-time-code fields.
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

  // A label's words without the controls inside it (a select's options, say).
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
      text: isField ? '' : clean(el.innerText || el.value || ''),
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

  function send(kind, el, extra = {}) {
    const event = {
      kind,
      target: target(el),
      rect: box(el),
      viewport: { x: 0, y: 0, w: window.innerWidth, h: window.innerHeight },
      url: location.href,
      page_title: document.title,
      ...extra,
    };
    try {
      chrome.runtime.sendMessage({ type: 'event', event });
    } catch {
      // The extension was reloaded; this page's listener is orphaned.
    }
  }

  const isTextField = (el) =>
    (el.tagName === 'INPUT' && TEXTUAL.test((el.getAttribute('type') || 'text').toLowerCase())) || el.tagName === 'TEXTAREA' || el.isContentEditable;

  document.addEventListener(
    'pointerdown',
    (e) => {
      if (!e.isTrusted || e.button !== 0) return;
      const el = e.target.closest?.(INTERACTIVE) || e.target;
      if (!(el instanceof Element)) return;
      // Typing into a field is recorded when the value changes; a click into it isn't a step.
      if (isTextField(el) || el.tagName === 'SELECT') return;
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

  document.addEventListener(
    'change',
    (e) => {
      if (!e.isTrusted) return;
      const el = e.target;
      if (el.tagName === 'SELECT') {
        send('select', el, { value: clean(el.selectedOptions[0]?.innerText || el.value) });
      } else if (isTextField(el)) {
        send('input', el, { value: isSensitive(el) ? '' : clean(el.value) });
      }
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
