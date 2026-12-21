'use strict';

const KEY_PAGE = 'https://velial6660.github.io/keys/';
let keySyncBusy = false;
let keySyncMessage = '';

function renderKeySync() {
  if (!S) return;
  $('#key-sync-form').hidden = S.key_page_linked;
  $('#key-sync-controls').hidden = !S.key_page_linked;
  $('#key-sync-status').textContent = keySyncMessage ? t(keySyncMessage) : S.key_page_linked ? t('key_sync_on') : '';
  $$('#key-sync button, #key-page-url').forEach(control => { control.disabled = keySyncBusy; });
}

function decode64(value) {
  if (typeof value !== 'string') throw 'invalid_data';
  return Uint8Array.from(atob(value.replaceAll('-', '+').replaceAll('_', '/')), c => c.charCodeAt(0));
}

function secretFromLink(link) {
  let page;
  try {
    page = new URL(link.trim());
  } catch (_) {
    throw 'invalid_link';
  }
  const expected = new URL(KEY_PAGE);
  if (page.origin !== expected.origin || page.username || page.password ||
      (page.pathname !== expected.pathname && page.pathname !== expected.pathname.slice(0, -1))) {
    throw 'invalid_link';
  }
  const secret = page.hash.slice(1);
  if (!/^[A-Za-z0-9_-]{43}$/.test(secret)) throw 'invalid_link';
  return secret;
}

async function getPageKey(secret, username) {
  const raw = decode64(secret);
  if (raw.length !== 32) throw 'invalid_link';
  if (!window.crypto?.subtle) throw 'crypto_unavailable';
  const digest = await crypto.subtle.digest('SHA-256', raw);
  const id = Array.from(new Uint8Array(digest).slice(0, 12), byte => byte.toString(16).padStart(2, '0')).join('');
  const controller = new AbortController();
  const deadline = setTimeout(() => controller.abort(), 10000);
  let response;
  let body;
  try {
    response = await fetch(KEY_PAGE + 'd/' + id + '.json', {
      cache: 'no-store', credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', signal: controller.signal,
    });
    if (response.ok) body = await response.text();
  } catch (_) {
    throw 'network';
  } finally {
    clearTimeout(deadline);
  }
  if (response.status === 404) throw 'not_found';
  if (!response.ok) throw 'network';
  if (body.length > 512000) throw 'invalid_data';
  let page;
  let revision;
  try {
    const file = JSON.parse(body);
    revision = Date.parse(file.u);
    if (file.v !== 1 || !Number.isSafeInteger(revision) || revision <= 0) throw 'invalid_data';
    const aesKey = await crypto.subtle.importKey('raw', raw, 'AES-GCM', false, ['decrypt']);
    const plaintext = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: decode64(file.iv) }, aesKey, decode64(file.ct));
    page = JSON.parse(new TextDecoder().decode(plaintext));
    if (!Array.isArray(page.keys)) throw 'invalid_data';
  } catch (_) {
    throw 'invalid_data';
  }
  const current = page.keys.find(item => item?.name === username
    && typeof item.token === 'string' && !(item.label || '').endsWith(' · прежний ключ'));
  if (!current) throw 'account_missing';
  return { accessKey: current.token, revision };
}

async function syncPage(link) {
  if (keySyncBusy || (link == null && !S?.key_page_linked)) return;
  keySyncBusy = true;
  const activeKeyId = S.active_key_id;
  keySyncMessage = 'key_sync_working';
  renderKeySync();
  try {
    const newSecret = link == null ? null : secretFromLink(link);
    const { username, secret, key_id } = await invoke('key_page_context');
    const source = newSecret || secret;
    if (!source) throw 'invalid_link';
    const page = await getPageKey(source, username);
    const result = await invoke('apply_page_key', { ...page, secret: source, link: newSecret !== null, keyId: key_id });
    if (S.active_key_id !== activeKeyId) return;
    S = result.settings;
    keySyncMessage = result.updated ? 'key_sync_updated' : newSecret ? 'key_sync_linked' : 'key_sync_latest';
    if (result.updated) {
      pings = {};
      renderAll();
      if (V.status === 'off') refreshPings();
    }
  } catch (e) {
    if (S.active_key_id === activeKeyId) {
      const code = 'key_sync_' + String(e);
      keySyncMessage = t(code) === code ? 'key_sync_failed' : code;
    }
  } finally {
    keySyncBusy = false;
    renderKeySync();
    if (S.active_key_id !== activeKeyId) syncPage();
  }
}

function initializeKeySync() {
  $('#key-sync-form').onsubmit = event => {
    event.preventDefault();
    const input = $('#key-page-url');
    const link = input.value.trim();
    input.value = '';
    syncPage(link);
  };
  $('#btn-check-key-page').onclick = () => syncPage();
  $('#btn-unlink-key-page').onclick = async () => {
    if (keySyncBusy) return;
    keySyncBusy = true;
    renderKeySync();
    try {
      const keyId = S.active_key_id;
      const updated = await invoke('unlink_key_page', { keyId });
      if (S.active_key_id !== keyId) return;
      S = updated;
      keySyncMessage = 'key_sync_unlinked';
    } catch (_) {
      keySyncMessage = 'key_sync_failed';
    } finally {
      keySyncBusy = false;
      renderKeySync();
    }
  };
  syncPage();
  setInterval(() => syncPage(), 60 * 60 * 1000);
}
