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
