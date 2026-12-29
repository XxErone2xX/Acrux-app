const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

function panel() {
  const calls = [], events = {};
  const document = {documentElement: {lang:"ko"}, hidden:false};
  const history = {enabled:true, shortcuts:true, problem:false, sharing:false, pending:0,
    shareTiles:false, pendingTiles:0, reviewedTiles:0, runs:[
    {id:301, goal:"shop", result:"dialog", canPin:true,shortcut:{backtracks:1,corners:2,savedMs:692},tiles:[{from:[-3,2],to:[-2,2],height:1}]},
    {id:302, goal:"fish", result:"unknown"},
    {id:303, goal:{place:0}, result:"unknown"},
  ].map(r=>({...r, legs:3, ms:4200, samples:23, changes:1, delta:65}))};
  const invoke = async (cmd, {action,id}) => {
    assert.equal(cmd,"route_learning");
    calls.push([action,id]);
    if (action==="clear") history.runs=[];
    if (action==="success" || action==="failure") history.runs.find(r=>r.id===id).result=action;
    if (action==="on" || action==="off") history.enabled=action==="on";
    if (action==="shortcutsOn" || action==="shortcutsOff") history.shortcuts=action==="shortcutsOn";
    if (action==="reference") history.runs.find(r=>r.id===id).referenceId=id;
    if (action==="share" || action==="withdraw") history.sharing=action==="share";
    if (action==="shareTiles" || action==="withdrawTiles") history.shareTiles=action==="shareTiles";
    return history;
  };
  let component, tick;
  const shadow = {
    addEventListener(type, fn) { events[type]=fn; },
    querySelector(q) { return q==="select" && history.runs.length ? {add() {}} : null; },
  };
  class HTMLElement {
    isConnected = true;
    attachShadow() { return shadow; }
    getClientRects() { return [1]; }
  }
  class HTMLButtonElement {}
  class HTMLSelectElement {}
  const context = {
    document, HTMLElement, HTMLButtonElement, HTMLSelectElement, Option:class {},
    window:{setInterval(fn){tick=fn;return 1;}, clearInterval(){tick=undefined;}},
    customElements:{define(name,ctor){assert.equal(name,"acrux-route-learning"); component = new ctor();}},
    exports:{}, require:()=>({invoke})
  };
  const source = fs.readFileSync(path.join(__dirname,"route-learning.ts"),"utf8");
  vm.runInNewContext(ts.transpileModule(source,{compilerOptions:{
    module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022
  }}).outputText,context);
  component.connectedCallback();
  return {calls,document,history,component,shadow,tick:()=>tick?.(),
    choose: id=>events.change({target:Object.assign(new HTMLSelectElement(),{value:String(id)})}),
    click: (op,id)=>events.click({target:Object.assign(new HTMLButtonElement(),{dataset:{op,id}})}),
  };
}

const settle = ()=>new Promise(setImmediate);

test("an attempted shortcut has a time estimate independent from outcome and visual correction",async ()=>{
  const p=panel();
  await settle();
  assert.match(p.shadow.innerHTML,/예상 단축 692 ms/);
  p.click("shortcutsOff");
  await settle();
  assert.match(p.shadow.innerHTML,/지름길 시도 꺼짐/);
  assert.equal(p.history.enabled,true);
  assert.equal(p.history.sharing,false);
  p.choose(302);
  await settle();
  assert.doesNotMatch(p.shadow.innerHTML,/예상 단축/);
  p.click("shortcutsOn");
  await settle();
  assert.equal(p.history.shortcuts,true);
});

test("candidate labels are directional and tile consent is separate in both directions",async ()=>{
  const p=panel();
  await settle();
  assert.match(p.shadow.innerHTML,/\(-3, 2\) → \(-2, 2\) · 1 점프 가능/);
  assert.match(p.shadow.innerHTML,/검증된 공통 구간 0/);
  p.click("shareTiles");
  await settle();
  assert.equal(p.history.sharing,false);
  assert.match(p.shadow.innerHTML,/data-op="withdrawTiles"/);
  p.click("share");
  await settle();
  p.click("withdrawTiles");
  await settle();
  assert.equal(p.history.sharing,true);
  assert.equal(p.history.shareTiles,false);
  p.document.documentElement.lang="ja";
  p.click("withdraw");
  await settle();
  assert.match(p.shadow.innerHTML,/タイル候補の共有/);
  p.document.documentElement.lang="en";
  p.click("share");
  await settle();
  assert.equal(p.history.shareTiles,false);
  assert.match(p.shadow.innerHTML,/Agree and share tile candidates/);
});

test("saving a reference or toggling corrections never grants sharing consent",async ()=>{
  const p=panel();
  await settle();
  assert.match(p.shadow.innerHTML,/동의하고 결과 공유/);
  assert.match(p.shadow.innerHTML,/data-op="reference"/);
  p.click("reference","301");
  await settle();
  assert.match(p.shadow.innerHTML,/data-op="unpin"/);
  p.click("off");
  await settle();
  assert.equal(p.history.sharing,false);
  p.click("share");
  await settle();
  assert.equal(p.history.enabled,false);
  assert.match(p.shadow.innerHTML,/공유 동의 철회/);
  p.click("withdraw");
  await settle();
  assert.equal(p.history.sharing,false);
});

test("only an unconfirmed attempt offers labels, and uses its ID when newer runs appear", async ()=>{
  const p=panel();
  await settle();
  assert.doesNotMatch(p.shadow.innerHTML,/data-op="success"/);
  assert.match(p.shadow.innerHTML,/미확인 2/);
  p.choose(302);
  await settle();
  assert.match(p.shadow.innerHTML,/data-id="302" data-op="failure"/);
  p.history.runs.unshift({...p.history.runs[2],id:304});
  p.click("failure","302");
  await settle();
  assert.deepEqual(p.calls.at(-1),["failure",302]);
  assert.equal(p.history.runs[0].result,"unknown");
  assert.doesNotMatch(p.shadow.innerHTML,/data-op="failure"/);
  p.choose(303);
  await settle();
  p.click("success","303");
  await settle();
  assert.match(p.shadow.innerHTML,/성공 2/);
});

test("correction, clear confirmation and hidden-page polling are independent",async ()=>{
  const p=panel();
  await settle();
  p.document.hidden=true;
  p.tick();
  assert.equal(p.calls.length,1);
  p.document.documentElement.lang="ja";
  p.click("off");
  await settle();
  assert.match(p.shadow.innerHTML,/補正オフ/);
  p.document.documentElement.lang="en";
  p.click("ask");
  await settle();
  assert.match(p.shadow.innerHTML,/Delete all/);
  p.click("cancel");
  await settle();
  assert.equal(p.history.runs.length,3);
  p.click("ask");
  await settle();
  p.click("clear");
  await settle();
  assert.equal(p.history.runs.length,0);
  assert.equal(p.history.enabled,false);
  p.component.disconnectedCallback();
  p.document.hidden=false;
  p.tick();
  assert.equal(p.calls.at(-1)[0],"clear");
});
