const $ = (id) => document.getElementById(id);
const send = (msg) => chrome.runtime.sendMessage(msg);
let showPair = false;

function show(id) {
  for (const s of ['pair', 'idle', 'live']) $(s).hidden = s !== id;
}

function error(text) {
  $('error').hidden = !text;
  $('error').textContent = text || '';
}

async function refresh() {
  const s = await send({ type: 'status' });
  const status = $('status');
  status.className = `status ${s.connected ? 'ok' : 'bad'}`;
  $('status-text').textContent = s.connected ? `Connected on port ${s.port}` : s.paired ? s.error : 'Not paired yet';
  $('port').value = s.port;
  if (s.rec) {
    show('live');
    $('count').textContent = `${s.rec.steps} step${s.rec.steps === 1 ? '' : 's'}`;
  } else if (!s.connected || showPair) {
    show('pair');
  } else {
    show('idle');
  }
}

$('gear').onclick = () => {
  showPair = !showPair;
  refresh();
};

$('save').onclick = async () => {
  error('');
  await send({ type: 'save-settings', token: $('token').value, port: $('port').value });
  showPair = false;
  await refresh();
  if ($('pair').hidden === false) error('Couldn’t connect. Check that OpenScribe is open and the token matches.');
};

$('start').onclick = async () => {
  error('');
  $('start').disabled = true;
  const r = await send({ type: 'start' });
  $('start').disabled = false;
  if (r.error) return error(r.error);
  window.close();
};

$('stop').onclick = async () => {
  error('');
  const r = await send({ type: 'stop' });
  if (r.error) return error(r.error);
  await refresh();
  if (r.rec?.failed)
    error(
      `${r.rec.failed} step${r.rec.failed === 1 ? '' : 's'} couldn’t be sent to OpenScribe, so the guide is missing them.`,
    );
};

refresh();
setInterval(refresh, 1500);
