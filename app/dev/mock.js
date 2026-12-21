// Browser-only mock of the Tauri backend, used to preview the UI on
// http://localhost:8766 (never loaded inside the real app).
(function () {
  const listeners = new Map();
  let settings = {
    has_token: location.hash !== '#new', token_masked: 'fptn:eyJ2ZXJza…••••', service_name: 'PusyaVPN',
    servers: [{ name: 'Amsterdam-1', host: 'nl1.example' }, { name: 'Frankfurt-1', host: 'de1.example' },
              { name: 'Helsinki-1', host: 'fi1.example' }, { name: 'Istanbul-1', host: 'tr1.example' }],
    lang: 'ru', theme: window.localStorage.getItem('preview-theme') || 'dark', server: 'auto', kill_switch: true, ad_block: true, split_enabled: true, split_mode: 'exclude',
    split_domains: '', bypass_method: 'sni-spoofing-yandex-26-4', sni: 'google.com', strategy: 'rolling-tunnel',
    autostart: true, connect_on_start: false, version: '1.0.3',
  };
  let state = { status: 'off', server: '', ip: '', since: 0, error: null };
  let connectionTimer;
  const emit = () => (listeners.get('vpn-state') || []).forEach(f => f({ payload: { ...state } }));
  const cmds = {
    get_settings: () => settings,
    save_settings: ({ patch }) => {
      if (patch.theme) localStorage.setItem('preview-theme', patch.theme);
      return (settings = { ...settings, ...patch });
    },
    set_token: ({ token }) => {
      if (!token.startsWith('fptn')) throw 'format';
      settings = { ...settings, has_token: true, server: 'auto' };
      return settings;
    },
    ping_servers: () => new Promise(r => setTimeout(() => r([
      { name: 'Amsterdam-1', ms: 42 }, { name: 'Frankfurt-1', ms: 58 }, { name: 'Helsinki-1', ms: 131 }, { name: 'Istanbul-1', ms: null }]), 400)),
    connect: () => {
      clearTimeout(connectionTimer);
      const server = settings.server === 'auto' ? 'Amsterdam-1' : settings.server;
      state = { status: 'connecting' };
      emit();
      connectionTimer = setTimeout(() => {
        state = { status: 'on', server, ip: '1.2.3.4', since: Date.now() };
        emit();
      }, 1800);
    },
    disconnect: () => {
      clearTimeout(connectionTimer);
      state = { status: 'off' };
      emit();
    },
    get_state: () => state,
    get_stats: () => ({ down: 9e6 + Math.random() * 4e6, up: 8e5 + Math.random() * 5e5 }),
    open_logs: () => {}, open_key_bot: () => {}, hide_window: () => {},
  };
  window.__TAURI__ = {
    core: { invoke: async (c, a) => cmds[c](a || {}) },
    event: { listen: async (name, f) => listeners.set(name, [...(listeners.get(name) || []), f]) },
    window: { getCurrentWindow: () => ({ minimize() {} }) },
    clipboardManager: { readText: async () => 'fptn:eyJ...' },
  };
})();
