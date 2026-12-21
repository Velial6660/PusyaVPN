'use strict';
const T = window.__TAURI__;
const invoke = T ? T.core.invoke : async () => { throw new Error('no tauri'); };
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];

const METHODS = [
  ['sni-spoofing-yandex-26-4', 'SNI · Yandex 26.4'],
  ['sni-spoofing-yandex-26-3', 'SNI · Yandex 26.3'],
  ['sni-spoofing-yandex-25', 'SNI · Yandex 25'],
  ['sni-spoofing-yandex-24', 'SNI · Yandex 24'],
  ['sni-spoofing-chrome-149', 'SNI · Chrome 149'],
  ['sni-spoofing-chrome-148', 'SNI · Chrome 148'],
  ['sni-spoofing-chrome-147', 'SNI · Chrome 147'],
  ['sni-spoofing-chrome-146', 'SNI · Chrome 146'],
  ['sni-spoofing-chrome-145', 'SNI · Chrome 145'],
  ['sni-spoofing-firefox-151', 'SNI · Firefox 151'],
  ['sni-spoofing-firefox-150', 'SNI · Firefox 150'],
  ['sni-spoofing-firefox-149', 'SNI · Firefox 149'],
  ['sni-spoofing-safari-26-5', 'SNI · Safari 26.5'],
  ['sni-spoofing-safari-26-4', 'SNI · Safari 26.4'],
  ['obfuscation', null],
];
const STRATEGIES = [['rolling-tunnel', 'strat_1'], ['dual-rolling-tunnel', 'strat_2'], ['triple-rolling-tunnel', 'strat_3']];

let S = null;            // settings view from backend
let V = { status: 'off' }; // vpn state
let pings = {};          // name -> ms | null
let screen = 'home';
let lang = 'ru';
let tick = null;
let changingKey = false;
let addingKey = false;
let keyError = '';
let connectionError = '';
let restoring = false;
let restoreError = false;
let diagnostics = null;
let diagnosticMessage = '';

const t = (k, vars) => {
  let s = (I18N[lang] && I18N[lang][k]) || I18N.ru[k] || k;
  if (vars) for (const [a, b] of Object.entries(vars)) s = s.replace('{' + a + '}', b);
  return s;
};

function applyI18n() {
  document.documentElement.lang = lang;
  $$('[data-i18n]').forEach(el => { el.textContent = t(el.dataset.i18n); });
  $$('[data-i18n-ph]').forEach(el => { el.placeholder = t(el.dataset.i18nPh); });
  $('#welcome-lang').value = lang;
  $('#btn-key-save').textContent = t(changingKey ? 'save' : 'btn_connect');
  showKeyError(keyError);
  $('#sel-method').innerHTML = METHODS.map(([v, l]) => `<option value="${v}">${l || t('obfuscation')}</option>`).join('');
  $('#sel-strategy').innerHTML = STRATEGIES.map(([v, k]) => `<option value="${v}">${t(k)}</option>`).join('');
}

/* ------------------------------------------------------------ navigation */
function show(name) {
  screen = name;
  $$('.screen').forEach(s => s.classList.toggle('on', s.id === 'scr-' + name));
  $$('#nav button').forEach(button => {
    const current = button.dataset.go === name;
    button.classList.toggle('on', current);
    if (current) button.setAttribute('aria-current', 'page');
    else button.removeAttribute('aria-current');
  });
  $('#nav').hidden = name === 'welcome' || name === 'domains';
  if (name === 'servers') { renderServers(); refreshPings(); }
  if (name === 'settings') renderSettings();
}
$$('#nav button').forEach(button => button.onclick = () => show(button.dataset.go));

const linuxDesktop = navigator.platform.startsWith('Linux');
const viewport = () => ({ width: window.innerWidth, height: window.innerHeight });

if (linuxDesktop && T) {
  let frame;
  window.addEventListener('resize', () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (!document.hidden && !document.fullscreenElement) {
        invoke('remember_window_size', viewport()).catch(console.error);
      }
    });
  });
}

function hideToTray() {
  return invoke('hide_window', linuxDesktop ? viewport() : {});
}

$('#btn-min').onclick = linuxDesktop ? hideToTray : () => T && T.window.getCurrentWindow().minimize();
$('#btn-close').onclick = hideToTray;

/* ------------------------------------------------------------- welcome */
function showWelcome(cancellable, add = false) {
  changingKey = cancellable;
  addingKey = add;
  $('#key-input').value = '';
  showKeyError('');
  $('#btn-key-save').textContent = t(changingKey ? 'save' : 'btn_connect');
  $('#btn-key-cancel').hidden = !cancellable;
  show('welcome');
  $('#key-input').focus();
}

function showKeyError(message) {
  keyError = message;
  const error = $('#key-err');
  error.textContent = message ? t(message) : '';
  error.hidden = !message;
  if (['key_required', 'key_empty', 'key_bad'].includes(message)) $('#key-input').setAttribute('aria-invalid', 'true');
  else $('#key-input').removeAttribute('aria-invalid');
}

$('#key-input').oninput = () => showKeyError('');
$('#welcome-lang').onchange = e => patch({ lang: e.target.value });
$('#btn-key-help').onclick = async () => {
  showKeyError('');
  try {
    await invoke('open_key_bot');
  } catch (_) {
    showKeyError('key_bot_unavailable');
  }
};
$('#btn-paste').onclick = async () => {
  const input = $('#key-input');
  showKeyError('');
  try {
    const text = (await T.clipboardManager.readText())?.trim();
    if (screen !== 'welcome' || input.disabled) return;
    if (text) input.value = text;
    else showKeyError('clipboard_empty');
  } catch (_) {
    if (screen === 'welcome' && !input.disabled) showKeyError('clipboard_unavailable');
  }
};
$('#btn-key-cancel').onclick = () => show('settings');
$('#key-form').onsubmit = async event => {
  event.preventDefault();
  const submit = $('#btn-key-save');
  if (submit.disabled) return;
  const input = $('#key-input');
  const token = input.value.trim();
  if (!token) {
    showKeyError('key_required');
    input.focus();
    return;
  }
  const controls = [input, submit, $('#btn-paste'), $('#btn-key-cancel'), $('#welcome-lang')];
  controls.forEach(control => { control.disabled = true; });
  showKeyError('');
  try {
    S = addingKey ? await invoke('add_saved_key', { accessKey: token }) : await invoke('set_token', { token });
  } catch (e) {
    const code = String(e);
    const messages = { empty: 'key_empty', format: 'key_bad', duplicate_key: 'key_duplicate', key_limit: 'key_limit' };
    showKeyError(Object.hasOwn(messages, code) ? messages[code] : 'key_store');
    return;
  } finally {
    controls.forEach(control => { control.disabled = false; });
    if (keyError) input.focus();
  }
  input.value = '';
  if (addingKey) {
    show('settings');
    return;
  }
  connectionError = '';
  pings = {};
  renderAll();
  show('home');
  if (!changingKey) await startConnection();
  else refreshPings();
};

/* ---------------------------------------------------------------- home */
function fmtTime(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const p = n => String(n).padStart(2, '0');
  return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}`;
}
function fmtRate(bps) {
  const u = lang === 'en' ? ['B/s', 'KB/s', 'MB/s'] : ['Б/с', 'КБ/с', 'МБ/с'];
  if (bps < 1024) return Math.round(bps) + ' ' + u[0];
  if (bps < 1024 * 1024) return (bps / 1024).toFixed(0) + ' ' + u[1];
  return (bps / 1048576).toFixed(1) + ' ' + u[2];
}

function renderHome() {
  const st = V.status;
  const dot = $('#status-dot'), btn = $('#btn-main'), sub = $('#sub');
  btn.disabled = restoring;
  clearInterval(tick); tick = null;
  sub.hidden = st === 'off';
  $('#stats').hidden = st !== 'on';
  const failure = errorMessage(connectionError);
  $('#connection-error').hidden = !connectionError;
  if ($('#connection-error-text').textContent !== failure) $('#connection-error-text').textContent = failure;
  $('#btn-error-server').hidden = st !== 'off';
  if (st === 'on') {
    dot.className = 'status-dot st-on';
    $('#status').textContent = t('st_on');
    btn.className = 'big stop'; btn.textContent = t('btn_disconnect');
    const session = V;
    const upd = async () => {
      sub.textContent = t('session_time', { time: fmtTime(Date.now() - session.since) });
      try {
        const s = await invoke('get_stats');
        if (V !== session) return;
        $('#dl').textContent = fmtRate(s.down); $('#ul').textContent = fmtRate(s.up);
      } catch (_) {}
    };
    upd(); tick = setInterval(upd, 1000);
  } else if (st === 'connecting' || st === 'reconnecting') {
    dot.className = 'status-dot st-wait';
    $('#status').textContent = t(st === 'connecting' ? 'st_wait' : 'st_re');
    $('#sub').textContent = t(st === 'connecting' ? 'st_wait_sub' : 'st_re_sub');
    btn.className = 'big stop'; btn.textContent = t('btn_cancel');
    $('#dl').textContent = $('#ul').textContent = '—';
  } else {
    dot.className = 'status-dot st-off';
    $('#status').textContent = t('st_off');
    btn.className = 'big go'; btn.textContent = t(connectionError ? 'retry' : 'btn_connect');
    $('#dl').textContent = $('#ul').textContent = '—';
  }
  renderServerCard();
  renderKillSwitch();
  renderDiagnostics();
}

function renderKillSwitch() {
  const engaged = Boolean(V.kill_switch_engaged);
  const blocking = engaged && V.status !== 'on';
  const card = $('#kill-card');
  card.hidden = !engaged && !S?.kill_switch && !restoring && !restoreError;
  card.classList.toggle('blocking', blocking || restoreError);
  const status = restoring ? 'kill_restoring' : restoreError ? 'kill_restore_failed'
    : blocking ? 'kill_blocking' : engaged ? 'kill_protected' : 'kill_ready';
  $('#kill-status').textContent = t(status);
  $('#kill-note').hidden = !blocking || restoring;
  $('#btn-restore').hidden = !blocking && !restoreError && !restoring;
  $('#btn-restore').disabled = restoring;
}

$('#btn-restore').onclick = async () => {
  if (restoring) return;
  restoring = true;
  restoreError = false;
  renderHome();
  try {
    await invoke('restore_internet');
    V = await invoke('get_state');
    restoreError = Boolean(V.kill_switch_engaged);
    if (!restoreError) {
      connectionError = '';
      toast(t('kill_restored'));
    }
  } catch (_) {
    restoreError = true;
  } finally {
    restoring = false;
    renderHome();
  }
};

function formatDiagnostics(report) {
  const server = report.server === 'auto' ? t('auto') : report.server === 'other' ? t('diag_other_server') : report.server;
  const result = [
    ['server_label', server],
    ['diag_connection', t('diag_' + report.connection)],
    ['diag_core', t('diag_' + report.core)],
    ['diag_tunnel', t('diag_' + report.tunnel)],
    ['diag_https', t('diag_' + report.https)],
    ['diag_dns', t('diag_' + report.dns)],
    ['kill_switch', t('diag_' + report.kill_switch)],
  ];
  if (report.error) result.push(['diag_last_error', errorMessage(report.error)]);
  return ['PusyaVPN ' + report.version, ...result.map(([label, value]) => t(label) + ': ' + value)].join('\n');
}

function renderDiagnostics() {
  $('#diagnostics-status').textContent = diagnosticMessage ? t(diagnosticMessage) : '';
  $('#diagnostics-report').hidden = !diagnostics;
  $('#btn-copy-report').hidden = !diagnostics;
  if (diagnostics) $('#diagnostics-report').textContent = formatDiagnostics(diagnostics);
}

$('#btn-diagnostics').onclick = async () => {
  const button = $('#btn-diagnostics');
  button.disabled = true;
  button.setAttribute('aria-expanded', 'true');
  $('#diagnostics-card').hidden = false;
  diagnostics = null;
  diagnosticMessage = 'diagnostics_running';
  renderDiagnostics();
  $('#diagnostics-card').scrollIntoView({ block: 'nearest' });
  try {
    diagnostics = await invoke('run_diagnostics');
    diagnosticMessage = diagnostics.https === 'ok' && diagnostics.dns === 'failed' ? 'diag_dns_hint' : '';
  } catch (_) {
    diagnosticMessage = 'diagnostics_failed';
  } finally {
    button.disabled = false;
    renderDiagnostics();
    $('#btn-copy-report').scrollIntoView({ block: 'nearest' });
  }
};

$('#btn-copy-report').onclick = async () => {
  if (!diagnostics) return;
  try {
    await T.clipboardManager.writeText(formatDiagnostics(diagnostics));
    diagnosticMessage = 'diagnostics_copied';
  } catch (_) {
    diagnosticMessage = 'diagnostics_copy_failed';
  }
  renderDiagnostics();
};

function renderServerCard() {
  if (!S) return;
  const auto = S.server === 'auto';
  const active = V.status === 'on' && V.server;
  const country = serverCountry(S.servers.find(s => s.name === (active || S.server)));
  $('#srv-flag').hidden = !country;
  $('#srv-flag').dataset.country = country;
  const detail = active && auto ? t('auto') : active && active !== S.server ? t('next_server', { name: S.server }) : '';
  $('#srv-title').textContent = active || (auto ? t('auto') : S.server);
  $('#srv-sub').textContent = detail;
  $('#srv-sub').hidden = !detail;
  const name = active ? V.server : (auto ? bestServer() : S.server);
  const ms = name ? pings[name] : undefined;
  const el = $('#srv-ping');
  el.textContent = ms == null ? '' : ms + ' ' + t('ms');
  el.className = 'ping' + (ms > 120 ? ' mid' : '');
}

function serverCountry(server) {
  if (!server) return '';
  const name = server.name.toLowerCase();
  if (/\bisp\b/.test(name)) return '';
  const known = { '31.77.144.238': 'se', '48.102.202.254': 'nl', '48.102.204.61': 'de', '194.1.133.141': 'fi' };
  if (Object.hasOwn(known, server.host)) return known[server.host];
  if (/\b(sweden|stockholm)\b/.test(name)) return 'se';
  if (/\b(netherlands|amsterdam)\b/.test(name)) return 'nl';
  if (/\b(germany|frankfurt|berlin)\b/.test(name)) return 'de';
  if (/\b(finland|helsinki)\b/.test(name)) return 'fi';
  return '';
}
function bestServer() {
  let best = null;
  for (const [n, ms] of Object.entries(pings)) if (ms != null && (best == null || ms < pings[best])) best = n;
  return best;
}

let toastTimer = null;
function toast(msg) {
  const el = $('#toast');
  el.textContent = msg; el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 7000);
}

function errorMessage(code) {
  if (!code) return '';
  const key = 'e_' + code;
  return t(key) === key ? t('e_connect') : t(key);
}

async function startConnection() {
  if (V.status !== 'off' || restoring) return;
  connectionError = '';
  restoreError = false;
  $('#toast').hidden = true;
  const requested = { ...V, status: 'connecting' };
  V = requested;
  renderHome();
  try {
    await invoke('connect');
  } catch (e) {
    if (V !== requested) return;
    onState({ ...requested, status: 'off', error: String(e) });
  }
}

$('#btn-main').onclick = async () => {
  if (V.status === 'off') {
    await startConnection();
    return;
  }
  connectionError = '';
  renderHome();
  try {
    await invoke('disconnect');
  } catch (_) {
    connectionError = 'disconnect';
    renderHome();
  }
};
$('#srv-card').onclick = $('#btn-error-server').onclick = () => show('servers');

/* ------------------------------------------------------------- servers */
function renderServers() {
  if (!S) return;
  const q = $('#srv-search').value.trim().toLowerCase();
  const list = S.servers.filter(s => !q || s.name.toLowerCase().includes(q));
  $('#srv-count').textContent = t('all_servers', { n: S.servers.length });
  $('#srv-list').innerHTML = list.map(s => {
    const ms = pings[s.name];
    const known = s.name in pings;
    const cls = ms == null ? 'bad' : ms > 120 ? 'mid' : '';
    const q = ms == null ? '' : ms <= 80 ? 'q3' : ms <= 160 ? 'q2' : 'q1';
    const txt = !known ? '…' : ms == null ? t('no_answer') : ms + ' ' + t('ms');
    const country = serverCountry(s);
    const flag = country ? `<span class="flag" data-country="${country}" aria-hidden="true"></span>` : '';
    return `<button type="button" class="row click" data-server="${escapeHtml(s.name)}">
      ${flag}
      <span class="t">${escapeHtml(s.name)}</span>
      <span class="ping ${cls}">${txt}</span>
      <span class="bars ${q}"><i></i><i></i><i></i></span>
      <span class="check" aria-hidden="true">✓</span></button>`;
  }).join('');
  $$('#scr-servers [data-server]').forEach(r => {
    const selected = r.dataset.server === S.server;
    r.classList.toggle('picked', selected);
    r.setAttribute('aria-pressed', selected);
    r.onclick = () => pickServer(r.dataset.server);
  });
}
$('#srv-search').oninput = renderServers;
async function pickServer(name) {
  S = await invoke('save_settings', { patch: { server: name } });
  connectionError = '';
  renderServers(); renderHome();
  if (V.status !== 'off') toast(t('change_server_hint'));
  show('home');
}
async function refreshPings() {
  const settings = S;
  try {
    const res = await invoke('ping_servers');
    if (settings !== S) return;
    pings = {};
    res.forEach(p => { pings[p.name] = p.ms; });
    if (screen === 'servers') renderServers();
    renderServerCard();
  } catch (_) {}
}
function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

/* ------------------------------------------------------------ settings */
function renderSettings() {
  if (!S) return;
  const theme = ['dark', 'light', 'gradient', 'pink', 'mono'].includes(S.theme) ? S.theme : 'dark';
  document.documentElement.dataset.theme = theme;
  $('#sel-theme').value = theme;
  renderKeySelector();
  $$('#scr-settings .sw').forEach(sw => {
    const checked = !!S[sw.dataset.key];
    sw.classList.toggle('on', checked);
    sw.setAttribute('aria-checked', checked);
  });
  $$('#scr-settings .seg').forEach(seg => $$('button', seg).forEach(button => {
    const selected = button.dataset.v === S[seg.dataset.key];
    button.classList.toggle('on', selected);
    button.setAttribute('aria-pressed', selected);
  }));
  $('#sel-method').value = S.bypass_method;
  $('#sel-strategy').value = S.strategy;
  $('[data-key="sni"]').value = S.sni;
  $$('.split-dep').forEach(r => r.classList.toggle('dis', !S.split_enabled));
  $$('.split-dep button, button.split-dep').forEach(button => { button.disabled = !S.split_enabled; });
  const ex = S.split_mode !== 'include';
  $('#domains-title').textContent = t(ex ? 'domains_ex' : 'domains_in');
  const n = domainList(S.split_domains).length;
  $('#domains-sub').textContent = n ? t('domains_custom', { n }) : t('domains_default');
  $('#key-masked').textContent = S.token_masked;
  $('#ver').textContent = 'PusyaVPN ' + S.version;
  renderKeySync();
}

function renderKeySelector() {
  if (!S) return;
  const select = $('#sel-key');
  const keys = S.saved_keys || [];
  select.replaceChildren(...keys.map(key => new Option(key.label, key.id)));
  select.value = String(S.active_key_id);
  select.disabled = V.status !== 'off' || keys.length < 2;
  $('#key-switch-note').hidden = V.status === 'off' || keys.length < 2;
}

$('#sel-key').onchange = async event => {
  const select = event.target;
  select.disabled = true;
  try {
    S = await invoke('select_saved_key', { id: Number(select.value) });
    keySyncMessage = '';
    diagnostics = null;
    diagnosticMessage = '';
    connectionError = '';
    pings = {};
    renderAll();
    refreshPings();
    syncPage();
  } catch (_) {
    renderKeySelector();
    show('home');
    toast(t('key_switch_failed'));
  }
};
function domainList(s) { return (s || '').split(/[\s,]+/).map(x => x.trim()).filter(Boolean); }

async function patch(p) {
  try {
    S = await invoke('save_settings', { patch: p });
  } catch (e) {
    if ('autostart' in p) toast(t('e_autostart'));
  }
  if (p.lang) { lang = S.lang; applyI18n(); renderAll(); }
  renderSettings();
  const affectsConnection = ['kill_switch', 'ad_block', 'split_enabled', 'split_mode', 'split_domains', 'bypass_method', 'sni', 'strategy'];
  if (V.status !== 'off' && Object.keys(p).some(k => affectsConnection.includes(k))) toast(t('applies_next'));
}
$$('#scr-settings .sw').forEach(sw => sw.onclick = () => patch({ [sw.dataset.key]: !sw.classList.contains('on') }));
$$('#scr-settings .seg').forEach(seg => $$('button', seg).forEach(button => button.onclick = () => patch({ [seg.dataset.key]: button.dataset.v })));
$('#sel-method').onchange = e => patch({ bypass_method: e.target.value });
$('#sel-theme').onchange = e => patch({ theme: e.target.value });
$('#use-obfuscation').onclick = () => patch({ bypass_method: 'obfuscation', sni: 'github.com', split_enabled: false });
$('#sel-strategy').onchange = e => patch({ strategy: e.target.value });
$('[data-key="sni"]').onchange = e => patch({ sni: e.target.value.trim() || 'github.com' });
$('#row-key').onclick = () => showWelcome(true);
$('#row-add-key').onclick = () => showWelcome(true, true);
$('#row-logs').onclick = () => invoke('open_logs');
$('#row-domains').onclick = () => {
  const ex = S.split_mode !== 'include';
  $('#domains-h').textContent = t(ex ? 'domains_ex' : 'domains_in');
  $('#domains-hint').textContent = t(ex ? 'domains_hint_ex' : 'domains_hint_in');
  $('#domains-input').value = domainList(S.split_domains).join('\n');
  $('#domains-input').placeholder = 'ru\nрф\nvk.com\nyandex.ru';
  show('domains');
};
$('#btn-domains-back').onclick = () => show('settings');
$('#btn-domains-save').onclick = async () => {
  await patch({ split_domains: domainList($('#domains-input').value).join(',') });
  show('settings');
};
$('#btn-domains-reset').onclick = () => { $('#domains-input').value = ''; };

/* ---------------------------------------------------------------- boot */
function renderAll() { renderHome(); renderServers(); renderSettings(); }

function onState(st) {
  V = st;
  if (st.error) connectionError = st.error;
  else if (st.status !== 'off') connectionError = '';
  renderHome();
  if (screen === 'settings') renderKeySelector();
}

(async function boot() {
  applyI18n();
  if (!T) { show('home'); return; }
  S = await invoke('get_settings');
  lang = S.lang || 'ru';
  applyI18n();
  await T.event.listen('vpn-state', e => onState(e.payload));
  await T.event.listen('tray-server-selected', ({ payload: [keyId, server] }) => {
    if (S?.active_key_id === keyId) {
      S.server = server;
      renderAll();
    }
  });
  onState(await invoke('get_state'));
  renderAll();
  if (!S.has_token) showWelcome(false); else { show('home'); refreshPings(); }
  initializeKeySync();
  setInterval(() => { if (S && S.has_token && V.status !== 'on') refreshPings(); }, 30000);
  document.addEventListener('contextmenu', e => { if (!e.target.closest('textarea,input')) e.preventDefault(); });
})();
