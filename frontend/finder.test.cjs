const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');
const ts = require('typescript');

const source = fs.readFileSync(path.join(__dirname, 'finder.ts'), 'utf8');
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
});
const context = { exports: {}, require(name) { assert.equal(name, './finder.css'); } };
vm.runInNewContext(compiled.outputText, context);
const { matches } = context.exports;
const open = () => assert.fail('matching a label must never start an action');
const entries = [
  { title: '저장된 위치', group: '이동', keywords: '길기록 지우기', open },
  { title: '낚시 장소 길 기록', group: '이동', keywords: 'fishing route', open },
  { title: '길 기록', group: '이동', keywords: 'record route 経路記録', open },
  { title: '길 기록 안내', group: '사용법', open },
  { title: '웹후크', group: '바이옴', keywords: 'webhook 웹훅 discord', open },
];
const titles = query => Array.from(matches(entries, query), entry => entry.title);

test('feature search ranks titles ahead of aliases and preserves the original list', () => {
  assert.deepEqual(titles('길기록'), ['길 기록', '길 기록 안내', '낚시 장소 길 기록', '저장된 위치']);
  assert.deepEqual(titles('이동 낚시'), ['낚시 장소 길 기록']);
  assert.deepEqual(titles('길 기록 낚시'), ['낚시 장소 길 기록']);
  assert.equal(matches(entries, '  '), entries);
  assert.deepEqual(titles(''), entries.map(entry => entry.title));
  assert.deepEqual(titles('missing'), []);
});

test('feature search handles punctuation, case, compatibility characters and alternatives', () => {
  for (const query of ['웹훅', 'WEB-hook', 'ＤＩＳＣＯＲＤ', '바이옴 웹 후크']) {
    assert.deepEqual(titles(query), ['웹후크']);
  }
  for (const query of ['経路 記録', 'record/route', 'Route · RECORD']) {
    assert.deepEqual(titles(query), ['길 기록']);
  }
});
