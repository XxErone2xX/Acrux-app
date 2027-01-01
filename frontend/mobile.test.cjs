const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');
const ts = require('typescript');

function mobileUI(extra = {}) {
  const source = fs.readFileSync(path.join(__dirname, 'mobile-ui.ts'), 'utf8');
  const context = { exports: {}, ...extra };
  vm.runInNewContext(ts.transpile(source, { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS }), context);
  return context.exports;
}

test('wireless debugging updates both the label and the connection color after a disconnect', () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const update = source.slice(source.indexOf('  const wireless = document.getElementById("adb-state")'), source.indexOf('  setText("biome-state"'));
  const node = { dataset: {} };
  for (const [connection, label] of [['pair','페어링 필요'], ['ok','연결됨'], ['off','연결 안 됨']]) {
    vm.runInNewContext(update, {
      document: { getElementById: id => id === 'adb-state' ? node : null },
      transport: { connection }, t: key => key,
      setText: (id, text) => { assert.equal(id, 'adb-state'); node.text = text; },
    });
    assert.equal(node.dataset.connection, connection);
    assert.ok(node.text.endsWith(label));
  }
});

test('only a deliberate edge swipe opens the menu, and dismissal follows the panel direction', () => {
  const { swipeAction } = mobileUI();
  assert.equal(swipeAction('page', 40, 120, 12), 'open');
  assert.equal(swipeAction('page', 120, 120, 12), null);
  assert.equal(swipeAction('page', 40, 18, 0), null);
  assert.equal(swipeAction('page', 40, 120, 112), null);
  assert.equal(swipeAction('drawer', 204, -85, 10), 'close');
  assert.equal(swipeAction('drawer', 50, 85, 10), null);
});

test('section scrolling, editing, multi-touch and cancelled drags do not open the drawer', () => {
  const { onSwipe } = mobileUI();
  const events = {};
  const view = { addEventListener(name, handler) { events[name] = handler; } };
  let calls = 0;
  function drag(tag, count = 1, cancel = false) {
    const target = { closest: selector => selector.split(', ').includes(tag) };
    events.touchstart({ target, touches: Array(count).fill({ clientX: 32, clientY: 100 }) });
    if (cancel) events.touchcancel();
    events.touchend({ changedTouches: [{ clientX: 144, clientY: 102 }] });
  }
  onSwipe(view, 'page', () => calls++);
  for (const tag of ['#jumps', 'input', 'select', 'textarea', '[contenteditable]', 'acrux-route-learning']) drag(tag);
  drag('div', 2);
  drag('div', 1, true);
  assert.equal(calls, 0);
  drag('div');
  assert.equal(calls, 1);
});

test('a delayed history card restores the reading position unless the user has scrolled', () => {
  let resize;
  const { positionPage } = mobileUI({ ResizeObserver: class {
    constructor(fn) { this.fn = fn; }
    observe() { resize = () => this.fn([], this); }
    disconnect() { resize = undefined; }
  } });
  const history = { isConnected: true, offsetHeight: 0 };
  const scroll = {
    isConnected: true, querySelector: () => history,
    get scrollTop() { return this.top; },
    set scrollTop(value) { this.top = Math.min(value, 500 + history.offsetHeight); },
  };
  for (const moved of [false, true]) {
    history.offsetHeight = 0;
    positionPage(scroll, 930);
    resize();
    assert.equal(scroll.scrollTop, 500);
    if (moved) scroll.scrollTop = 170;
    history.offsetHeight = 480;
    resize();
    assert.equal(scroll.scrollTop, moved ? 170 : 930);
    assert.equal(resize, undefined);
  }
});

test('Android back dismisses the active panel before leaving its page', () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const part = source.slice(source.indexOf('const mobileWindow ='), source.indexOf('document.addEventListener("change"'));
  const panel = () => ({ open: false, close() { this.open = false; } });
  const finder = { ...panel(), remove() { this.removed = true; } };
  let consent = {click(){ consent = null; }};
  const context = { window: {}, page: 'move', drawer: panel(), guide: null,
    document: { querySelector: q => q.startsWith('#route-consent') ? consent : finder.open ? finder : null },
    closeGuide() { context.guide = null; }, select(page) { context.page = page; } };
  vm.runInNewContext(ts.transpile(part), context);
  const back = context.window.acruxMobileBack;
  assert.equal(back(), true);
  assert.equal(consent, null);
  assert.equal(context.page, 'move');
  for (const modal of [context.drawer, finder]) {
    modal.open = true;
    assert.equal(back(), true);
    assert.equal(modal.open, false);
    assert.equal(context.page, 'move');
  }
  assert.equal(finder.removed, true);
  context.guide = {};
  assert.equal(back(), true);
  assert.equal(context.guide, null);
  assert.equal(context.page, 'move');
  assert.equal(back(), true);
  assert.equal(context.page, 'home');
  assert.equal(back(), false);
});

test('each drawer tab opens its own settings page and keeps the previous reading position', () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const tabs = source.slice(source.indexOf('type Tab ='), source.indexOf('interface NavigationOptions'));
  const select = source.slice(source.indexOf('function select('), source.indexOf('function setText('));
  const pages = ['home', 'fish', 'move', 'biome', 'items', 'bot', 'log', 'settings'];
  const scroll = { scrollTop: 0 };
  const saved = [];
  const app = {
    page: 'home', pageMemory: new Map(), pendingJump: '', tabKey: 'acrux.mobile.tab',
    element(id) { assert.equal(id, 'scroll'); return scroll; },
    localStorage: { setItem(key, value) { assert.equal(key, app.tabKey); saved.push(JSON.parse(value)); } },
    render() { scroll.scrollTop = app.pageMemory.get(app.page) ?? 0; },
  };
  vm.runInNewContext(ts.transpile(tabs + select + 'function ids() { return tabs.map(([id]) => id); }'), app);
  assert.deepEqual(Array.from(app.ids()), pages);
  for (const [i, id] of pages.entries()) {
    app.select(id);
    assert.equal(app.page, id);
    scroll.scrollTop = 50 + i;
    app.select(id);
    assert.equal(scroll.scrollTop, 50 + i);
  }
  assert.deepEqual(saved, pages.slice(1));
  for (const [i, id] of pages.entries()) {
    app.select(id);
    assert.equal(scroll.scrollTop, 50 + i);
  }
});

function setupGuide() {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const part = (start, end) => source.slice(source.indexOf(start), source.indexOf(end));
  const rules = [
    part('function recoveryLink(', 'function showProblem('),
    part('const savedPlaces =', 'function navigationField('),
    part('const guideSteps:', 'function syncSetup('),
    part('function startGuide(', 'function closeGuide('),
    'function selected() { return guideSteps[guide.id][guide.index]; }',
    'function missing(id) { return guideSteps[id][incompleteStep(id)]?.title; }',
  ].join('\n');
  const context = { nav: {positions: {}, fish: 0, sell: 0}, current: {}, transport: { quiet: false }, renderGuide() {} };
  vm.runInNewContext(ts.transpile(rules, { target: ts.ScriptTarget.ES2022 }), context);
  return context;
}

test('setup follows the actual grants, then explains where to expose Fish before calibration', () => {
  const app = setupGuide();
  assert.equal(app.missing('ready'), '접근성 권한 켜기');
  app.current.inputReady = true;
  assert.equal(app.missing('ready'), '화면 캡처 시작');
  app.current.captureReady = true;
  assert.match(app.missing('ready'), /방해 금지/);
  app.transport.quiet = true;
  assert.equal(app.incompleteStep('ready'), -1);
  app.resumeGuide('fish');
  assert.match(app.selected().body, /Fish/);
  app.current.calibrated = true;
  assert.equal(app.incompleteStep('fish'), -1);
  app.current.inputReady = false;
  assert.equal(app.missing('ready'), '접근성 권한 켜기');
});

test('movement checks both joystick points, skips optional jump and opens the requested route even if saved', () => {
  const app = setupGuide();
  const positions = app.nav.positions;
  positions.stick_edge = [1, 1];
  app.routeGuide('sell');
  assert.equal(app.selected().position, 'stick_edge');
  positions.stick_center = [0, 0];
  app.resumeGuide('move');
  assert.equal(app.selected().position, 'menu_btn');
  for (const name of ['menu_btn', 'reset_btn', 'reset_confirm']) positions[name] = [.5, .5];
  assert.equal(app.missing('move'), '낚시 장소 길 기록');
  app.nav.fish = 2;
  assert.equal(app.incompleteStep('move'), -1);
  assert.equal(app.missing('sell'), '판매 장소 길 기록');
  app.nav.sell = 1;
  assert.equal(app.missing('sell'), '대화 버튼 위치');
  for (const name of ['talk_btn', 'dialog_pos', 'sell_fish_pos', 'first_fish_pos', 'sell_all_pos', 'confirm_sell_pos']) positions[name] = [0, 0];
  assert.equal(app.missing('sell'), '판매 자동 보정');
  positions.shop_close_pos = [0, 1];
  assert.equal(app.incompleteStep('sell'), -1);
  for (const place of ['fish', 'sell']) {
    app.routeGuide(place);
    assert.equal(app.selected().route, place);
  }
});

test('mobile troubleshooting links navigate without automatically running, resetting or granting permissions', () => {
  const app = setupGuide();
  for (const [error, action] of [
    ['화면 캡처 꺼짐 · 앱에서 시작', 'go:ready'], ['방해 금지 접근을 허용하세요.', 'go:ready'],
    ['판매 장소의 길을 먼저 기록하세요.', 'record:sell'], ['낚시 장소의 길을 먼저 기록하세요.', 'record:fish'],
    ['조이스틱을 지정하세요.', 'resume:move'],
    ['낚시 자동 보정이 필요합니다.', 'resume:fish'], ['웹후크를 설정해 주세요.', 'go:biome-macro'],
    ['페어링 실패', 'go:wireless'], ['다른 오류', 'go:recent'],
  ]) assert.equal(app.recoveryLink(error, 'fish-test')[1], action, error);
  assert.equal(app.recoveryLink('저장 실패', 'edit:spawn')[1], 'go:spawn');
  assert.equal(app.recoveryLink('예외', 'refresh')[1], 'retry');
});

test('hidden mobile UI cancels its timer and a late reply cannot restart polling', async () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const fragment = source.slice(source.indexOf('let pollTimer:'));
  const timers = new Set(), replies = [], events = [];
  let changed;
  const document = { hidden: false, addEventListener(name, fn) {
    assert.equal(name, 'visibilitychange');
    changed = fn;
  }};
  const context = {
    document, Event, render() {}, request: 0,
    refresh: () => new Promise(resolve => replies.push(resolve)),
    window: {
      dispatchEvent: event => events.push(event.type),
      clearTimeout: timer => timers.delete(timer),
      setTimeout(fn, delay) { assert.equal(delay, 500); timers.add(fn); return fn; },
    },
  };
  vm.runInNewContext(ts.transpileModule(fragment, { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText, context);
  assert.equal(replies.length, 1);
  document.hidden = true; changed();
  assert.equal(context.request, 1);
  document.hidden = false; changed();
  assert.equal(replies.length, 2);
  replies[0]();
  await new Promise(setImmediate);
  assert.equal(timers.size, 0);
  replies[1]();
  await new Promise(setImmediate);
  assert.equal(timers.size, 1);
  assert.deepEqual(events, ['acrux-ready']);
  document.hidden = true; changed();
  assert.equal(timers.size, 0);
});

test('mobile spawn guidance and pad labels have English and Japanese text', () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const tsv = fs.readFileSync(path.join(__dirname, '../android/app/src/main/assets/i18n/mobile.tsv'), 'utf8');
  const rows = new Map(tsv.split('\n').map(line => {
    const [ko, en, ja] = line.split('\t');
    return [ko, [en,ja]];
  }));
  const guide = [...source.matchAll(/body: "([^"]*(?:스폰을 원점으로|재설정 후 패드가 나타나면)[^"]*)"/g)];
  assert.equal(guide.length, 2);
  for (const key of ['전체 메뉴', '메뉴 열기', '스폰과 이동 거리', '이동 거리 보정 (%)', '스폰 경로 · {0}구간',
    '스폰 기준 타일 이동 · 화면 캡처 대기', ...guide.map(match => match[1])]) {
    const [en, ja] = rows.get(key) ?? [];
    assert.ok(en && ja, key);
    if (key.includes('{0}')) assert.ok(en.includes('{0}') && ja.includes('{0}'));
  }
  assert.doesNotMatch(source, /탑뷰|목적지 타일|경유 지점|spawn-tiles-v1/);
});

test('biome start and stop stay mutually exclusive while the overlay changes state', () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const controls = source.slice(source.indexOf('function syncBiomeControls()'), source.indexOf('async function perform('));
  const start = {}, stop = {};
  const context = {
    busy: false, biome: { settings: { enabled: false } },
    document: { querySelector: selector => selector === '#biome-start' ? start : stop },
  };
  vm.runInNewContext(ts.transpile(controls), context);
  for (const enabled of [false, true]) for (const busy of [false, true]) {
    context.biome.settings.enabled = enabled;
    context.busy = busy;
    context.syncBiomeControls();
    assert.equal(start.disabled, busy || enabled);
    assert.equal(stop.disabled, busy || !enabled);
  }
});
