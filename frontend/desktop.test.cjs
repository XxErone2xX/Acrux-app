const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');
const ts = require('typescript');
const defaults = JSON.parse(fs.readFileSync(path.join(__dirname, 'desktop-defaults.json'), 'utf8'));
const source = fs.readFileSync(path.join(__dirname, 'desktop.ts'), 'utf8');

function desktop(options = {}) {
  let config = structuredClone(defaults);
  const calls = [], errors = [], elements = [];
  const current = { generation: 0, phase: 'idle', version: '0.1.0', captureReady: true, inputReady: true,
    gameAvailable: false, calibrated: false, positions: null, message: '대기 중', recording: null,
    macroRunning: false, settingsError: null,
    featureStatuses: Object.fromEntries(['mfish','mpop','mblood','mitem','mmerch','mcraft','mmatch'].map(name => [name, { running: false, msg: '대기', error: null, completedAt: 0 }])),
    stats: { success: 0, junk: 0, fail: 0, full: 0 }, totals: { success: 1, junk: 0, fail: 0, full: 0 },
    tuning: { biteSeconds: 60, leadMs: 0, targetPercent: 0, deadband: 0, clickMs: 20, clickGapMs: 45, castRetries: 3, adaptive: false, tapAbove: false } };
  class Element {
    constructor(tag) { this.tag = tag; this.children = []; this.listeners = {}; this.style = {}; elements.push(this); }
    setAttribute(key, value) { this[key] = value; }
    removeAttribute(key) { delete this[key]; }
    append(...children) { this.children.push(...children); }
    addEventListener(event, fn) { (this.listeners[event] ??= []).push(fn); }
    emit(event, init = {}) { for (const fn of this.listeners[event] ?? []) fn({ preventDefault() {}, ...init }); }
    getBoundingClientRect() { return { left: 10, top: 40, width: 200, height: 100 }; }
    setPointerCapture(id) { this.pointer = id; }
    getContext() { return { putImageData: image => { this.image = image; } }; }
    showModal() { this.open = true; }
    close() { this.open = false; this.emit('close'); }
    remove() { this.removed = true; }
    focus() {}
  }
  const invoke = async (name, payload) => {
    calls.push([name, structuredClone(payload)]);
    if (name === 'desktop_update_status') return options.startup(payload);
    if (name === 'desktop_window') return;
    if (name === 'mods_list') return { mods: [] };
    if (name === 'macro_settings') { if (options.configError) throw new Error(options.configError); return structuredClone(config); }
    if (name === 'save_macro_settings') {
      if (options.saveWait) await options.saveWait;
      if (payload.config.mfish.bite_max > 600) throw new Error('낚시 설정의 범위를 확인하세요.');
      config = structuredClone(payload.config); ++current.generation; return structuredClone(config);
    }
    if (name === 'online_status') { if (options.onlineError) throw new Error(options.onlineError); return { share: true, online: 12 }; }
    if (name === 'desktop_mac_access' && options.access) return structuredClone(options.access);
    if (name === 'desktop_record' && options.recordError) throw new Error(options.recordError);
    if (name === 'desktop_snapshot' && options.snapshotError) throw new Error(options.snapshotError);
    if (name === 'desktop_snapshot') return options.snapshot;
    if (name === 'desktop_link' && payload.site === 'update') return;
    if (name === 'desktop_open_game') { current.gameAvailable = true; return structuredClone(current); }
    if (name === 'macro_action') {
      if (payload.action !== 'stop') assert.equal(payload.generation, current.generation);
      if (!['start','stop'].includes(payload.action)) throw new Error(`Unexpected macro action ${payload.action}`);
      ++current.generation;
      current.macroRunning = payload.action === 'start';
      current.phase = current.macroRunning ? 'searching' : 'idle';
      current.featureStatuses.mfish.running = current.macroRunning && config.mfish.enabled;
      return structuredClone(current);
    }
    if (name === 'desktop_arrive') {
      if (options.arrivalError) throw new Error(options.arrivalError);
      return;
    }
    if (name === 'desktop_navigation' || name === 'desktop_cancel_pick' || name === 'desktop_record' || name === 'desktop_move_place' || name === 'desktop_route_clear') return;
    throw new Error(`Unexpected command ${name}`);
  };
  const modules = {
    './finder': { openFinder() {} }, './desktop.css': {},
    '@tauri-apps/api/core': { invoke }, './desktop-defaults.json': defaults,
    './discord': { discordState: () => invoke('discord_state'), linkDiscord: () => invoke('discord_login'),
      cancelDiscord: () => invoke('discord_cancel'), unlinkDiscord: () => invoke('discord_logout') },
    './engine': {
      status: async () => { if (options.statusError) throw new Error(options.statusError); return structuredClone(current); },
      control: async (action, generation) => {
        calls.push(['control', { action, generation }]);
        if (action !== 'stop') assert.equal(generation, current.generation);
        ++current.generation; current.phase = action === 'start' ? 'searching' : 'idle'; return structuredClone(current);
      },
      macroAction: (action, payload = {}, generation) => invoke('macro_action', { action, payload, generation }),
    },
    './biome': {
      biomeStatus: async () => {
        if (options.biomeError) throw new Error(options.biomeError);
        return { settings: { enabled: options.monitor ?? false }, history: [], current: null, owner: '', watching: false,
          stoppedOnExit: options.stoppedOnExit ?? false };
      },
      saveBiome: async (field, value) => {
        calls.push(['save_biome', { field, value }]);
        options.monitor = value;
        return { settings: { enabled: value } };
      },
    },
  };
  const focus = new Set();
  const window = { dispatchEvent: event => errors.push(event.detail),
    addEventListener: (key, fn) => { if (key === 'focus') focus.add(fn); },
    removeEventListener: (key, fn) => { if (key === 'focus') focus.delete(fn); },
  };
  if (options.startup) window.__TAURI_INTERNALS__ = {};
  const storage = options.storage ?? new Map();
  vm.runInNewContext(ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, esModuleInterop: true } }).outputText, {
    exports: {}, require: name => { assert.ok(name in modules, name); return modules[name]; },
    window, HTMLElement: Element, navigator: { language: 'ko-KR' },
    document: { createElement: tag => new Element(tag), body: new Element('body'),
      getElementById: id => id === 'main' ? new Element('main') : null, querySelector: () => null },
    location: { href: 'http://localhost/desktop/index.html' }, URL, structuredClone, ArrayBuffer, DataView, Uint8ClampedArray,
    localStorage: { getItem: key => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value) },
    CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options.detail; } },
    ImageData: class { constructor(data, width, height) { Object.assign(this, { data, width, height }); } }, setTimeout: options.timer ?? setTimeout,
  });
  return { get api() { return window.acruxDesktopApi; }, window, calls, current, errors, elements, focus, stored: () => structuredClone(config) };
}

const flush = async () => { for (let i=0;i<24;i++) await Promise.resolve(); };

async function nativeWindow(options = {}) {
  const app = desktop({ ...options, startup: () => ({ phase: 'ready' }) });
  await flush();
  app.elements.find(el => el.tag === 'script').emit('load');
  await app.api('state', {});
  return app;
}

test('closing once drains in-flight settings before releasing the webview without stopping the session', async () => {
  let resume;
  const app = await nativeWindow({ saveWait: new Promise(resolve => { resume = resolve; }) });
  const pending = app.api('set_config', { patch: { mfish: { ...defaults.mfish, enabled: true } } });
  await flush();
  let flushed = 0;
  app.window.acruxFlushSettings = async () => { ++flushed; return true; };
  const closing = app.window.acruxRequestClose(false);
  await app.window.acruxRequestClose(false);
  const actions = () => app.calls.filter(([name]) => name === 'desktop_window').map(([,p]) => p.action);
  assert.deepEqual(actions(), ['ready']);
  assert.equal(flushed, 1);
  resume();
  await Promise.all([pending, closing]);
  assert.deepEqual(actions(), ['ready', 'background']);
  assert.equal(app.stored().mfish.enabled, true);
  assert.equal(app.calls.some(([name]) => name === 'macro_action'), false);
});

test('failed flush leaves the window interactive and quit remains distinct from background', async () => {
  const app = await nativeWindow();
  const buttons = app.elements.find(el => el.className === 'desktop-session').children.filter(el => !el.hidden);
  app.window.acruxFlushSettings = async () => false;
  buttons[0].emit('click');
  await flush();
  assert.equal(app.elements.find(el => el.tag === 'body').inert, false);
  app.window.acruxFlushSettings = async () => true;
  buttons[1].emit('click');
  await flush();
  assert.deepEqual(app.calls.filter(([name]) => name === 'desktop_window').map(([,p]) => p.action), ['ready', 'quit']);
});

test('startup waits for native readiness and can skip a slow update before starting the app', async () => {
  const timers = [];
  const app = desktop({
    timer: fn => timers.push(fn),
    startup: ({ skip }) => skip ? { phase: 'ready' } : { phase: 'downloading', run: 104, percent: 45 },
  });
  await flush();
  assert.equal(app.api, undefined);
  const panel = app.elements.find(el => el.className === 'alpha-startup');
  assert.match(panel.children[1].textContent, /#104.*45%/);
  assert.equal(panel.children[2].value, 45);
  panel.children[3].emit('click');
  timers.shift()();
  await flush();
  assert.equal(typeof app.api, 'function');
  assert.equal(panel.removed, true);
  assert.deepEqual(app.calls.map(([name, args]) => [name, args.skip]), [
    ['desktop_update_status', false], ['desktop_update_status', true],
  ]);
});

test('startup opens the installed UI once if the update status reply fails', async () => {
  const app = desktop({ startup: () => { throw Error('disconnected'); } });
  await flush();
  assert.equal(typeof app.api, 'function');
  assert.equal(app.elements.filter(el => el.tag === 'script').length, 1);
  assert.equal(app.calls.at(-1)[1].skip, true);
});

function updateReport(overrides = {}) {
  return { available: { run: 117, commit: 'a'.repeat(40) }, checking: false, failed: false,
    canInstall: true, startupIssue: null, ...overrides };
}

test('the update button survives an initial status arriving before the desktop script load event', async () => {
  for (const available of [null, { run: 119, commit: 'b'.repeat(40) }]) {
    const app = desktop({ startup: () => ({ phase: 'ready' }) });
    await flush();
    Object.assign(app.current, { alphaBuild: 118, update: updateReport({ available }) });
    await app.api('state', {});
    app.elements.find(el => el.tag === 'script').emit('load');
    await app.api('poll', {});
    const rows = app.elements.filter(el => el.className === 'desktop-session');
    assert.equal(rows.length, 1);
    const button = rows[0].children[0];
    assert.equal(button.hidden, false);
    assert.equal(button.textContent, available ? '새 버전 있음' : '업데이트 확인');
    await button.onclick();
    assert.ok(app.elements.some(el => el.className === 'card alpha-update' && !el.removed));
    const actions = app.calls.filter(([name]) => name === 'desktop_window').map(([,p]) => p.action);
    assert.deepEqual(actions, available ? ['ready'] : ['ready', 'check']);
  }
});

test('update dismissal survives a new settings window only within the same native session', async () => {
  const storage = new Map();
  async function open(started) {
    const app = desktop({ storage });
    Object.assign(app.current, { alphaBuild: 116, featureStats: { started }, update: updateReport() });
    await app.api('state', {});
    return app.elements.find(e => e.tag === 'aside');
  }
  const notice = await open(82);
  notice.children.at(-1).children[0].emit('click');
  assert.equal(await open(82), undefined);
  assert.ok(await open(83));
});

test('live updates leave the macro running and open releases only on demand', async () => {
  const app = desktop();
  app.current.alphaBuild = 102;
  const initial = await app.api('state', {});
  assert.equal(initial.alphaBuild, 102);
  assert.equal(initial.version, '0.1.0');
  Object.assign(app.current, { macroRunning: true, phase: 'searching', update: updateReport() });
  const notices = () => app.elements.filter(e => e.tag === 'aside' && !e.removed);
  const poll = () => app.api('poll', {});
  assert.equal((await poll()).macro_on, true);
  await poll();
  assert.equal(notices().length, 1);
  assert.equal(notices()[0].role, 'status');
  const [close, open, restart] = notices()[0].children.at(-1).children;
  assert.equal(restart.disabled, true);
  restart.emit('click');
  assert.equal(app.calls.some(([name]) => name === 'desktop_window'), false);
  assert.equal(app.calls.some(([name]) => name === 'desktop_link'), false);
  open.emit('click');
  await flush();
  assert.equal(app.calls.at(-1)[1].site, 'update');
  close.emit('click');
  await poll();
  assert.equal(notices().length, 0);
  app.current.update.available = { run: 118, commit: 'b'.repeat(40) };
  await poll();
  assert.equal(notices().length, 1);
  assert.equal(app.calls.some(([name]) => ['macro_action', 'control', 'save_macro_settings'].includes(name)), false);
  assert.equal(app.current.macroRunning, true);
});

test('tray users can reopen the notice and restart only after a successful settings flush', async () => {
  const app = await nativeWindow();
  Object.assign(app.current, { alphaBuild: 116, update: updateReport({ startupIssue: '이번 업데이트를 건너뛰었습니다.' }) });
  await app.api('poll', {});
  const button = app.elements.find(el => el.className === 'desktop-session').children[0];
  const card = () => app.elements.find(el => el.tag === 'aside' && !el.removed);
  assert.equal(button.textContent, '새 버전 있음');
  assert.equal(card().children[0].children[0].textContent, 'Alpha #116 → #117');
  assert.match(card().children[1].textContent, /건너뛰/);
  card().children.at(-1).children[0].emit('click');
  await app.api('poll', {});
  assert.equal(card(), undefined);
  button.onclick();
  const restart = card().children.at(-1).children.at(-1);
  assert.equal(restart.disabled, false);
  const actions = () => app.calls.filter(([name]) => name === 'desktop_window').map(([,p]) => p.action);
  app.window.acruxFlushSettings = async () => false;
  restart.emit('click');
  await flush();
  assert.deepEqual(actions(), ['ready']);
  app.window.acruxFlushSettings = async () => true;
  restart.emit('click');
  await flush();
  assert.deepEqual(actions(), ['ready', 'update']);
});

test('manual check distinguishes offline, up-to-date and elevated builds without an automatic restart', async () => {
  const app = await nativeWindow();
  Object.assign(app.current, { alphaBuild: 116, update: updateReport({ available: null, failed: true }) });
  await app.api('poll', {});
  const button = app.elements.find(el => el.className === 'desktop-session').children[0];
  const card = () => app.elements.find(el => el.tag === 'aside' && !el.removed);
  assert.equal(button.textContent, '업데이트 확인 실패');
  app.current.update.checking = true;
  await button.onclick();
  assert.equal(card().children[0].textContent, '업데이트 확인 중');
  app.current.update = updateReport({ available: null });
  await app.api('poll', {});
  assert.equal(card().children[0].textContent, '최신 버전입니다');
  app.current.update = updateReport({ canInstall: false, startupIssue: '관리자 권한으로 실행 중입니다.' });
  await app.api('poll', {});
  assert.match(card().children[1].textContent, /관리자 권한/);
  assert.deepEqual(card().children.at(-1).children.map(el => el.textContent), ['닫기', '릴리스 보기']);
  assert.deepEqual(app.calls.filter(([name]) => name === 'desktop_window').map(([,p]) => p.action), ['ready','check']);
});

test('monitoring, recovery and recording keep the update action disabled', async () => {
  for (const [monitor, extra] of [[true, {}], [false, { recoveryLeft: 0 }], [false, { phase: 'recording' }]]) {
    const app = await nativeWindow({ monitor });
    Object.assign(app.current, { alphaBuild: 116, update: updateReport(), ...extra });
    await app.api('poll', {});
    assert.equal(app.elements.find(el => el.tag === 'aside').children.at(-1).children.at(-1).disabled, true);
  }
});

test('state retains usable default configuration when native or optional services fail', async () => {
  const app = desktop({ configError: 'profile unavailable', statusError: 'state unavailable', biomeError: 'biome unavailable', onlineError: 'online unavailable' });
  const state = await app.api('state', {});
  assert.equal(state.config.lang, defaults.lang);
  assert.ok(state.config.mfish && Array.isArray(state.config.move.places));
  assert.equal(state.status[0], 'stopped');
  assert.equal(state.error, undefined, 'the original UI can still initialize its controls');
  assert.ok(app.errors.some(error => /state unavailable/.test(error)));
});

test('rejected tuning cannot poison subsequent independent native configuration saves', async () => {
  const app = desktop(); await app.api('state', {});
  const invalid = await app.api('set_config', { patch: { mfish: { ...defaults.mfish, bite_max: 9999 } } });
  assert.match(invalid.error, /범위/);
  assert.equal(invalid.config.mfish.bite_max, 60);
  const valid = await app.api('set_config', { patch: { mitem: { ...defaults.mitem, enabled: true } } });
  assert.equal(valid.error, undefined);
  assert.equal(app.stored().mfish.bite_max, 60);
  assert.equal(app.stored().mitem.enabled, true);
  assert.equal(app.calls.some(([name]) => name === 'save_tuning' || name === 'save_online' || name === 'save_biome'), false);
});

test('Roblox background control starts off and persists independently of the tray and macro', async () => {
  const app = desktop();
  const initial = await app.api('state', {});
  assert.notEqual(initial.config.game_background, true);
  const enabled = await app.api('set_config', { patch: { game_background: true } });
  assert.equal(enabled.config.game_background, true);
  await app.api('set_config', { patch: { online_share: true } });
  assert.equal(app.stored().game_background, true);
  const rejected = await app.api('set_config', { patch: { game_background: false, mfish: { ...defaults.mfish, bite_max: 9999 } } });
  assert.equal(rejected.config.game_background, true);
  assert.ok(rejected.error);
  await app.api('set_config', { patch: { game_background: false } });
  assert.equal(app.stored().game_background, false);
  assert.equal(app.calls.some(([name]) => name === 'desktop_window' || name === 'macro_action'), false);
});

test('stop preempts a pending native save and its stale start cannot run', async () => {
  let resume; const gate = new Promise(resolve => { resume = resolve; });
  const app = desktop({ saveWait: gate }); await app.api('state', {});
  const pending = app.api('set_config', { patch: { mfish: { ...defaults.mfish, enabled: true }, macro_on: true } });
  await flush();
  const stopped = app.api('set_config', { patch: { macro_on: false } }); await flush();
  assert.ok(app.calls.some(([name,p]) => name === 'macro_action' && p.action === 'stop'));
  resume(); await Promise.all([pending, stopped]);
  assert.equal(app.calls.some(([name,p]) => name === 'macro_action' && p.action === 'start'), false);
  assert.equal(app.stored().macro_on, false);
});

function snapshot() {
  const buffer = new ArrayBuffer(8 + 400 * 200 * 4), header = new DataView(buffer);
  header.setUint32(0, 400, true); header.setUint32(4, 200, true);
  return buffer;
}

test('the frozen picker accepts a reverse drag on a scaled capture and preserves route actions', async () => {
  const app = desktop({ snapshot: snapshot() }); await app.api('state', {});
  const pick = app.api('mpos_region', { feat: 'base', key: 'ocr_region' });
  await flush();
  const canvas = app.elements.find(el => el.tag === 'canvas');
  canvas.emit('pointerdown', { button: 0, pointerId: 2, clientX: 150, clientY: 120 });
  canvas.emit('pointermove', { pointerId: 2, clientX: 30, clientY: 60 });
  canvas.emit('pointerup', { pointerId: 2, clientX: 30, clientY: 60 });
  const region = await pick;
  assert.deepEqual([...region.pos], [.1,.2,.7,.8]);
  assert.deepEqual(app.stored().base.ocr_region, [.1,.2,.7,.8]);
  await app.api('move_record', { place: 2 });
  await app.api('move_place', { place: 3 });
  assert.ok(app.calls.some(([name,p]) => name === 'desktop_record' && p.place === 2));
  assert.ok(app.calls.some(([name,p]) => name === 'desktop_move_place' && p.place === 3));
  assert.equal(app.calls.some(([name]) => name === 'desktop_waypoint'), false);
});

test('a cancelled picker saves nothing and a new selection only uses the frozen frame', async () => {
  const app = desktop({ snapshot: snapshot() }); await app.api('state', {});
  const pick = app.api('mpos_region', { feat: 'base', key: 'notice_region' });
  await flush();
  assert.ok(app.elements.some(el => el.textContent?.includes('Cannot Fish')));
  app.elements.find(el => el.tag === 'dialog').emit('cancel');
  assert.match((await pick).error, /취소/);
  assert.equal(app.calls.some(([name]) => name === 'save_macro_settings'), false);
  const point = app.api('play_pos', { which: 'play' }); await flush();
  const canvas = app.elements.filter(el => el.tag === 'canvas').at(-1);
  const click = { button: 0, pointerId: 3, clientX: 50, clientY: 70 };
  canvas.emit('pointerdown', click); canvas.emit('pointerup', click);
  assert.deepEqual([...(await point).pos], [.2,.3]);
  assert.deepEqual(app.stored().play.pos, [.2,.3]);
  assert.equal(app.calls.some(([name]) => name.startsWith('desktop_pick')), false);
});

test('readonly snapshot uses actual RGBA and cannot send game input', async () => {
  const buffer = new ArrayBuffer(16), header = new DataView(buffer);
  header.setUint32(0,2,true); header.setUint32(4,1,true);
  new Uint8Array(buffer,8).set([1,2,3,255,4,5,6,255]);
  const app = desktop({ snapshot: buffer });
  const result = await app.api('game_view', {});
  assert.equal(result.ok, true);
  const canvas = app.elements.find(el => el.tag === 'canvas');
  assert.deepEqual([...canvas.image.data], [1,2,3,255,4,5,6,255]);
  assert.equal(Object.keys(canvas.listeners).length, 0);
  assert.deepEqual(app.calls.map(([name]) => name), ['desktop_snapshot']);
});

test('desktop search focuses a section or row, including entries without a selector', async () => {
  const script = fs.readFileSync(path.join(__dirname, '../src/web/app.js'), 'utf8');
  const visit = script.slice(script.indexOf('async function visitSetting('), script.indexOf('function openDesktopFinder('));
  const focused = [], scrolled = [];
  const target = id => ({ tabIndex: -1, id, focus: () => focused.push(id), classList: { add() {}, remove() {} } });
  const header = target('header'), back = target('back'), row = target('setting');
  const sec = { scrollTop: 850, querySelector: selector => selector === '.sec-head' ? header : { closest: () => row } };
  const page = { querySelector: selector => selector === '.sec.active' ? sec : back };
  const context = {
    busy: false, current: 'mfeat', Tutorial: { isOpen: () => false },
    $: id => id === 'page-mfeat' ? page : null,
    selectSection() {}, Jump: { reveal: (section, item) => scrolled.push(item.id) },
    setTimeout() {},
  };
  vm.runInNewContext(visit, context);
  await context.visitSetting('mfeat', 'mf-fish', '');
  assert.equal(sec.scrollTop, 0);
  await context.visitSetting('mfeat', 'mf-fish', '[data-fish-auto]');
  sec.querySelector = () => null;
  await context.visitSetting('mfeat', '');
  assert.deepEqual(focused, ['header', 'setting', 'back']);
  assert.deepEqual(scrolled, ['setting']);
});

test('native save rejection restores failed form values while preserving a newer unrelated edit', async () => {
  const app = fs.readFileSync(path.join(__dirname, '../src/web/app.js'), 'utf8');
  const fragment = app.slice(app.indexOf('let saving = Promise.resolve()'), app.indexOf('// ---------------------------------------------------------------- 로그'));
  const renders = [], problems = [], context = {
    window: { acruxDesktopApi() {}, addEventListener() {} }, config: { mfish: { bite_max: 9999 }, mitem: { enabled: true } },
    pending: { mfish: { bite_max: 9999 }, game_background: true }, saveTimer: null, LOCAL_KEYS: ['mfish','mitem'],
    api: async () => ({ config: { mfish: { bite_max: 60 }, mitem: { enabled: false } }, error: '범위 오류' }),
    desktopProblem: reason => problems.push(reason),
    toast() {}, renderSummary() {}, renderMpos() {}, rerenderMove() {}, setTimeout() {}, clearTimeout() {},
  };
  for (const name of ['fillGameBackground','fillPlay','fillBiome','fillMpop','fillRet','renderMfish','renderMitem','renderMmerch','renderMcraft','renderMmatch','renderMblood']) context[name] = () => renders.push(name);
  vm.runInNewContext(fragment, context);
  context.saveTimer = 1;
  assert.equal(await context.window.acruxFlushSettings(), false);
  assert.equal(await context.window.acruxFlushSettings(), true);
  assert.equal(context.config.mfish.bite_max,60);
  assert.equal(context.config.mitem.enabled,true);
  assert.deepEqual(problems, ['범위 오류']);
  assert.ok(renders.includes('renderMfish'));
  assert.ok(renders.includes('fillGameBackground'));
});


test('new result calibration reaches the main UI without erasing it on a partial later observation', async () => {
  const app = desktop();
  app.current.positions = { panel: [.2,.2,.8,.8], reel: [.1,.2,.9,.8], fish: [.3,.7], bar: [.2,.3,.8,.4], result: [.2,.25,.8,.7], close: [.75,.3], title: [.5,.3] };
  const complete = await app.api('state', {});
  assert.deepEqual(complete.config.mfish.result_region, [.2,.25,.8,.7]);
  assert.deepEqual(complete.config.mfish.close_pos, [.75,.3]);
  assert.deepEqual(complete.config.mfish.title_pos, [.5,.3]);
  app.current.positions = { panel: [.2,.2,.8,.8], reel: [.1,.2,.9,.8], fish: [.3,.7], bar: [.2,.3,.8,.4], result: null };
  const partial = await app.api('state', {});
  assert.deepEqual(partial.config.mfish.result_region, complete.config.mfish.result_region);
  assert.deepEqual(partial.config.mfish.close_pos, complete.config.mfish.close_pos);
});

test('partial movement changes keep places and native route recordings', async () => {
  const app = desktop();
  const before = await app.api('state', {});
  const result = await app.api('set_config', { patch: { move: { reset_wait: 6 } } });
  assert.equal(result.config.move.reset_wait, 6);
  assert.deepEqual(result.config.move.places, before.config.move.places);
  assert.equal(app.calls.find(([name]) => name === 'save_macro_settings')[1].editPlaces, undefined);
});
test('poll returns real tile logs with the native cursor, including identical consecutive messages', async () => {
  const app = desktop();
  const entry = {seq: 20, time: 1700000000, color: 'd', msg: 'major=1 minor=2 x=10 y=20'};
  Object.assign(app.current,{logSeq:21, logs:[entry,{...entry,seq:21}], recoveryLeft:5, featureStats:{session:{crafted:4},all:{crafted:19},since:1720000000}});
  const page = await app.api('poll',{since:19});
  assert.equal(page.seq,21);
  assert.deepEqual(page.logs,app.current.logs);
  assert.equal(page.crash.left,5);
  assert.equal(page.stats.session.crafted,4);
  assert.equal(page.stats.all.crafted,19);
});

test('arrival commits immediately or returns the save error', async () => {
  const result = await desktop().api('move_arrive', {});
  assert.equal(result.saved, true);
  assert.equal(result.pending, undefined);
  const rejected = await desktop({ arrivalError: '길 기록을 저장하지 못했습니다.' }).api('move_arrive', {});
  assert.match(rejected.error, /저장하지 못했습니다/);
  assert.equal(rejected.saved, undefined);
});

test('spawn recording shows the active place and finishes without a timed waypoint', async () => {
  const app = desktop();
  Object.assign(app.current, { phase: 'recording', recording: { place: 2, elapsed: 3.5 } });
  const { move } = await app.api('poll', {});
  assert.equal(move.running, true);
  assert.equal(move.measuring.place, 2);
  assert.equal((await app.api('move_arrive', {})).saved, true);
  assert.ok(app.calls.some(([name]) => name === 'desktop_arrive'));
  assert.ok(!app.calls.some(([name]) => name === 'desktop_waypoint'));
});

test('shared desktop movement panel distinguishes spawn routes and stable input timelines', () => {
  const web = fs.readFileSync(path.join(__dirname, '../src/web/app.js'), 'utf8');
  const section = (from, to) => web.slice(web.indexOf(from), web.indexOf(to,web.indexOf(from)));
  const panel = section('const tileMode =', 'const craftPlaceOk =') +
    section('const move = ()', 'function renderMoveCustom') +
    section('const MPOS_CUSTOM =', 'setInterval(() =>') +
    '({ routeOk, panel: MPOS_CUSTOM });';
  const old = { feat: 'mfish', key: 'fish_spot', name: 'Fish', route: { ev: [[0, 'w', 1]], len: 1 } };
  const visual = { ...old, route: { origin: 'spawn-tiles-v1', marks: [{}, {}] } };
  const current = { ...old, route: { origin: 'spawn-tiles-v2', legs: [{x: 0, y: -1000000, jump: false}] } };
  const env = { window: { acruxDesktopApi: true }, config: { move: { places: [old, current] } }, esc: String };
  const { routeOk, panel: ui } = vm.runInNewContext(panel, env);
  assert.equal(routeOk(old), false);
  assert.equal(routeOk(visual), false);
  assert.equal(routeOk(current), true);
  const events = {}, saved = [];
  env.queueSave = patch => saved.push(patch.move.walk_percent);
  env.document = {querySelectorAll: () => []};
  const field = {
    value: '100', validity: { valid: true }, dataset: {moveSet: 'walk_percent'},
    addEventListener(type, callback) { events[type] = callback; },
  };
  const el = {
    querySelectorAll: selector => selector === '[data-move-set]' ? [field] : [],
    querySelector: selector => selector.includes('walk_percent') ? field : null,
  };
  ui.movebase(el);
  field.value = '103.2';
  events.input();
  field.value = '152';
  field.validity.valid = false;
  events.input();
  events.change();
  assert.equal(field.value, '103.2');
  assert.deepEqual(saved, [103.2]);
  assert.doesNotMatch(el.innerHTML, /기준 장소|data-move-base|wa_time|w_time/);
  assert.match(el.innerHTML, /reset_wait/);
  assert.match(el.innerHTML, /이전 길은 한 번 다시 기록/);
  assert.match(el.innerHTML, /walk_percent/);
  assert.match(el.innerHTML, /<acrux-route-learning>/);
  assert.doesNotMatch(el.innerHTML, /tilt_px|o_time/);
  ui.places(el, 'mfish');
  assert.match(el.innerHTML, /이전 경로/);
  assert.doesNotMatch(el.innerHTML, /탑뷰|바닥을|목적지 타일|화면 밖/);
  assert.match(el.innerHTML, /WASD와 Space/);
  assert.match(el.innerHTML, /1구간/);
  assert.match(el.innerHTML, /data-move-go="0" disabled/);
  assert.match(el.innerHTML, /스폰 경로/);
  assert.doesNotMatch(el.innerHTML, /data-move-go="1" disabled|기준 장소/);
  const stable = vm.runInNewContext(panel, { ...env, window: {} });
  assert.equal(stable.routeOk(old), true);
  assert.equal(stable.routeOk(current), false);
});

test('Mac preview asks only for capture and never retries game input on focus', async () => {
  const access = { capture: false, input: false, monitor: false };
  const app = desktop({ access, snapshotError: 'macOS 권한 확인 · 화면 기록' });
  assert.match((await app.api('game_view', {})).error, /화면 기록/);
  await flush();
  const dialogs = () => app.elements.filter(e => e.className === 'card mac-access' && e.open);
  assert.equal(dialogs().length, 1);
  assert.ok(app.elements.some(e => e.textContent === '화면 기록 · 확인 필요'));
  assert.ok(!app.elements.some(e => /손쉬운 사용|입력 모니터링/.test(e.textContent)));
  assert.equal(app.elements.filter(e => e.textContent === '허용 요청' && !e.hidden).length, 1);
  app.elements.find(e => e.textContent === '허용 요청' && !e.hidden).emit('click');
  await flush();
  assert.equal(app.calls.filter(([cmd, a]) => cmd === 'desktop_mac_access' && a.action === 'capture').length, 1);
  assert.equal(app.calls.filter(([cmd, a]) => cmd === 'desktop_mac_access' && a.action === 'screenSettings').length, 1);
  await app.api('game_view', {});
  assert.equal(dialogs().length, 1);
  access.capture = true;
  for (const listener of app.focus) listener();
  await flush();
  assert.ok(app.elements.some(e => e.textContent === '화면 기록 · 허용됨'));
  assert.equal(app.calls.filter(([cmd]) => cmd === 'desktop_snapshot').length, 2);
  assert.equal(app.calls.some(([cmd]) => cmd === 'macro_action'), false);
  dialogs()[0].close();
  assert.equal(app.focus.size, 0);
});

test('Mac recording shows keyboard monitoring, never prompts on focus or starts a second recording', async () => {
  const access = { capture: false, input: true, monitor: false };
  const app = desktop({ access, recordError: 'macOS 권한 확인 · 입력 모니터링' });
  await app.api('state', {});
  await app.api('move_record', { place: 2 });
  await flush();
  const checks = () => app.calls.filter(([name]) => name === 'desktop_mac_access').map(([,p]) => p.action);
  assert.deepEqual(checks(), ['status']);
  assert.ok(app.elements.some(e => e.textContent === '입력 모니터링 · 확인 필요'));
  assert.ok(!app.elements.some(e => e.textContent === '화면 기록 · 확인 필요'));
  app.elements.find(e => e.textContent === '허용 요청' && !e.hidden).emit('click');
  await flush();
  assert.deepEqual(checks(), ['status', 'monitor', 'monitorSettings']);
  access.monitor = true;
  for (const listener of app.focus) listener();
  await flush();
  assert.deepEqual(checks(), ['status', 'monitor', 'monitorSettings', 'status']);
  assert.ok(app.elements.some(e => e.textContent === '입력 모니터링 · 허용됨'));
  assert.equal(app.calls.filter(([cmd]) => cmd === 'desktop_record').length, 1);
});

test('editing live settings and saving after an F7 stop never restart the spawn route', async () => {
  const app = desktop();
  Object.assign(app.current, { macroRunning: true, phase: 'moving' });
  await app.api('state', {});
  const edit = { ret: { ps_link: 'https://www.roblox.com/share?code=example&type=Server' } };
  await app.api('set_config', { patch: edit });
  assert.equal(app.current.macroRunning, true);
  assert.equal(app.current.phase, 'moving');
  Object.assign(app.current, { macroRunning: false, phase: 'idle' });
  await app.api('set_config', { patch: { ret: { ...edit.ret, start_wait: 5 } } });
  assert.equal(app.current.macroRunning, false);
  assert.equal(app.calls.some(([cmd]) => cmd === 'macro_action'), false);
  assert.equal(app.stored().ret.start_wait, 5);
});

test('rejoin awaits the debounced form save and does not open an old link on failure', async () => {
  const app = fs.readFileSync(path.join(__dirname, '../src/web/app.js'), 'utf8');
  const fragment = app.slice(app.indexOf("let retPending ="), app.indexOf('function updateRet('));
  const calls = [];
  let click, finish;
  const context = {
    $: () => ({ addEventListener: (_, fn) => click = fn }),
    flushSave: () => new Promise(resolve => { finish = resolve; }),
    api: async name => { calls.push(name); return { ok: true, manual: true }; },
    toast: message => calls.push(message),
  };
  vm.runInNewContext(fragment, context);
  const failed = click();
  assert.deepEqual(calls, []);
  finish(false); await failed;
  assert.deepEqual(calls, []);
  const saved = click();
  await click();
  assert.deepEqual(calls, []);
  finish(true); await saved;
  assert.equal(calls[0], 'ret_test');
  assert.match(calls[1], /직접 입장/);
});

test('F3 start failure is displayed once even if the log request is repeated', async () => {
  const app = desktop();
  const msg = 'F3 시작 실패 · 낚시 장소의 길을 먼저 기록하세요.';
  app.current.logs = [{ seq: 1, time: Date.now()/1000 + 1, msg }];
  await app.api('poll', {});
  await app.api('poll', {});
  assert.deepEqual(app.errors, [msg]);
});

test('biome start awaits a pending link edit and a native exit stays off on the next poll', async () => {
  let resume;
  const options = { saveWait: new Promise(resolve => { resume = resolve; }) };
  const app = desktop(options);
  await app.api('state', {});
  const edit = app.api('set_config', { patch: { biome: { ...defaults.biome, player: 'Name', ps_link: 'https://roblox.com/share?code=demo' } } });
  const start = app.api('biome_control', { enabled: true });
  await flush();
  const actions = () => app.calls.filter(([kind]) => kind === 'save_biome').map(([, data]) => data.value);
  assert.deepEqual(actions(), []);
  resume();
  await edit;
  assert.equal((await start).enabled, true);
  assert.equal((await app.api('poll', {})).biome.enabled, true);
  options.monitor = false;
  options.stoppedOnExit = true;
  const afterExit = (await app.api('poll', {})).biome;
  assert.equal(afterExit.enabled, false);
  assert.equal(afterExit.stoppedOnExit, true);
  await app.api('set_config', { patch: { online_share: true } });
  assert.deepEqual(actions(), [true]);
  assert.equal(app.stored().biome.enabled, false);
  await app.api('biome_control', { enabled: false });
  assert.deepEqual(actions(), [true, false]);
});
