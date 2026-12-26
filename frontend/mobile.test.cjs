const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');
const ts = require('typescript');

test('hidden mobile UI cancels its timer and a late reply cannot restart polling', async () => {
  const source = fs.readFileSync(path.join(__dirname, 'main.ts'), 'utf8');
  const fragment = source.slice(source.indexOf('let pollTimer:'));
  const timers = new Set(), replies = [];
  let changed;
  const document = { hidden: false, addEventListener(name, fn) {
    assert.equal(name, 'visibilitychange');
    changed = fn;
  }};
  const context = {
    document, render() {}, request: 0,
    refresh: () => new Promise(resolve => replies.push(resolve)),
    window: {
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
  for (const key of ['스폰과 이동 거리', '이동 거리 보정 (%)', '스폰 경로 · {0}구간',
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
