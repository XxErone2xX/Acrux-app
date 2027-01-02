const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const ts = require("typescript");

function panel(options={}) {
  const calls = [], events = {};
  let dialog;
  const document = {
    addEventListener(type,fn){events[type]=fn;},
    querySelector: () => null,
    documentElement: {lang:options.lang ?? "ko"}, hidden:false,
    getElementById: id => dialog?.id === id ? dialog : null,
    body: {append(el) {dialog=el;}},
    createElement(tag) {
      assert.equal(tag,"dialog");
      const yes={},no={},error={hidden:true};
      return {
        yes,no,error,setAttribute() {},
        querySelector: q=>q==="[data-accept]" ? yes : q==="[data-decline]" ? no : error,
        showModal(){this.open=true;},close(){this.open=false;},remove(){dialog=undefined;},
      };
    },
  };
  const history = {enabled:true, shortcuts:true, problem:false, sharing:false, pending:0,
    shareTiles:false, pendingTiles:0, reviewedTiles:0, runs:[
    {id:301, goal:"shop", result:"dialog", canPin:true,shortcut:{backtracks:1,corners:2,savedMs:692},tiles:[{from:[-3,2],to:[-2,2],height:1}]},
    {id:302, goal:"fish", result:"unknown"},
    {id:303, goal:{place:0}, result:"unknown"},
  ].map(r=>({...r, legs:3, ms:4200, samples:23, changes:1, delta:65}))};
  const invoke = async (cmd, {action,id}) => {
    assert.equal(cmd,"route_learning");
    calls.push([action,id]);
    if (action==="needsConsent") {
      if (options.hang) { options.hang=false; return new Promise(()=>{}); }
      if (options.failRead) { options.failRead=false; throw Error("bridge"); }
      return options.prompt ?? false;
    }
    if (action==="clear") history.runs=[];
    if (action==="success" || action==="failure") history.runs.find(r=>r.id===id).result=action;
    if (action==="on" || action==="off") history.enabled=action==="on";
    if (action==="shortcutsOn" || action==="shortcutsOff") history.shortcuts=action==="shortcutsOn";
    if (action==="reference") Object.assign(history.runs.find(r=>r.id===id),{referenceId:id,autoReference:false});
    if (action==="unpin") Object.assign(history.runs.find(r=>r.referenceId===id),{referenceId:null,autoReference:false});
    if (action==="acceptDetails" && options.fail) throw Error("save");
    if (action==="acceptDetails" || action==="declineSharing") {
      history.sharing=history.shareTiles=action==="acceptDetails";
    }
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
    window:{clearTimeout(){},setTimeout(fn,ms){if(ms===4000) events.timeout=fn;else events.retry=fn;return 1;},addEventListener(type,fn){events[type]=fn;},setInterval(fn){tick=fn;return 1;}, clearInterval(){tick=undefined;}},
    customElements:{define(name,ctor){assert.equal(name,"acrux-route-learning"); component = new ctor();}},
    exports:{}, require:()=>({invoke})
  };
  const source = fs.readFileSync(path.join(__dirname,"route-learning.ts"),"utf8");
  vm.runInNewContext(ts.transpileModule(source,{compilerOptions:{
    module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022
  }}).outputText,context);
  if (!options.unmounted) component.connectedCallback();
  return {calls,document,history,component,shadow,tick:()=>tick?.(),online:()=>events.online(),
    ready:()=>events["acrux-ready"](),events,get dialog(){return dialog;},
    choose: id=>events.change({target:Object.assign(new HTMLSelectElement(),{value:String(id)})}),
    click: (op,id)=>events.click({target:Object.assign(new HTMLButtonElement(),{dataset:{op,id}})}),
  };
}

const settle = ()=>new Promise(setImmediate);

test("a route reference can be set or removed without turning on sharing",async ()=>{
  const p=panel();
  await settle();
  assert.doesNotMatch(p.shadow.innerHTML,/첫 성공|자동으로 정한/);
  p.click("reference","301");
  await settle();
  assert.match(p.shadow.innerHTML,/직접 지정한 기준/);
  assert.doesNotMatch(p.shadow.innerHTML,/기준 고정/);
  p.click("unpin","301");
  await settle();
  assert.match(p.shadow.innerHTML,/화면 기준으로 지정/);
  assert.doesNotMatch(p.shadow.innerHTML,/기준 해제/);
  assert.equal(p.history.sharing || p.history.shareTiles,false);
  assert.deepEqual(p.calls.slice(-2),[["reference",301],["unpin",301]]);
});

test("reconnecting wakes the sender without opening settings or changing consent",async ()=>{
  const p=panel();
  await settle();
  Object.assign(p.history,{sharing:true,pending:17});
  p.tick();
  await settle();
  assert.doesNotMatch(p.shadow.innerHTML,/data-op="retry|전송 대기 17/);
  p.click("ask");
  await settle();
  assert.match(p.shadow.innerHTML,/아직 보내지 않은 기록도 지워집니다/);
  p.component.disconnectedCallback();
  p.online();
  await settle();
  assert.deepEqual(p.calls.at(-1),["online",undefined]);
  assert.equal(p.history.sharing,true);
  assert.equal(p.history.shareTiles,false);
});

test("an attempted shortcut has a time estimate independent from outcome and visual correction",async ()=>{
  const p=panel();
  await settle();
  assert.match(p.shadow.innerHTML,/예상 단축 692 ms/);
  assert.match(p.shadow.innerHTML,/<details data-id="301"><summary>이동 상세<\/summary>[\s\S]*표본 23[\s\S]*예상 단축 692 ms[\s\S]*<\/details>/);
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

test("the initial prompt needs no settings page and sends only one explicit decision",async ()=>{
  const p=panel({prompt:true,unmounted:true});
  await p.ready();
  assert.ok(p.dialog.open);
  assert.match(p.dialog.innerHTML,/게임 내 좌표와 높이/);
  assert.match(p.dialog.innerHTML,/90일/);
  assert.match(p.dialog.innerHTML,/명암 변화/);
  assert.match(p.dialog.innerHTML,/기기에서 지우고/);
  assert.doesNotMatch(p.dialog.innerHTML,/checkbox|테스터|학습|빌드/);
  assert.equal(p.dialog.innerHTML.match(/<button/g).length,2);
  assert.deepEqual(p.calls.map(([action])=>action),["needsConsent"]);
  p.dialog.yes.onclick();
  p.dialog.yes.onclick();
  await settle();
  assert.deepEqual(p.calls.map(([action])=>action),["needsConsent","acceptDetails"]);
  assert.ok(p.history.sharing && p.history.shareTiles);
  assert.equal(p.dialog,undefined);
});

test("cancel, no and a failed save never grant permission",async ()=>{
  const previous=panel({prompt:false,unmounted:true});
  await previous.ready();
  assert.equal(previous.dialog,undefined);
  const p=panel({prompt:true,unmounted:true,fail:true,lang:"en"});
  await p.ready();
  assert.match(p.dialog.innerHTML,/Share route data/);
  p.dialog.yes.onclick();
  await settle();
  assert.equal(p.dialog.error.hidden,false);
  p.dialog.no.onclick();
  await settle();
  assert.equal(p.dialog,undefined);
  assert.equal(p.history.sharing || p.history.shareTiles,false);
  const q=panel({prompt:true,unmounted:true,lang:"ja"});
  await q.ready();
  assert.match(q.dialog.innerHTML,/共有しない/);
  q.dialog.oncancel({preventDefault(){}});
  await settle();
  assert.deepEqual(q.calls.map(([a])=>a),["needsConsent","declineSharing"]);
});

test("earlier partial permissions remain visible without separate switches or a wider grant",async ()=>{
  const p=panel();
  await settle();
  assert.match(p.shadow.innerHTML,/\(-3, 2\) → \(-2, 2\) · 1 점프 가능/);
  assert.doesNotMatch(p.shadow.innerHTML,/data-op="(share|shareTiles|withdraw|withdrawTiles)"/);
  p.history.sharing=true;
  p.tick();
  await settle();
  assert.match(p.shadow.innerHTML,/이동 결과만 공유 중/);
  assert.equal(p.history.sharing,true);
  assert.equal(p.history.shareTiles,false);
  Object.assign(p.history,{sharing:false,shareTiles:true});
  p.tick();
  await settle();
  assert.match(p.shadow.innerHTML,/구간 정보만 공유 중/);
  p.click("declineSharing");
  await settle();
  assert.equal(p.history.sharing || p.history.shareTiles,false);
});

test("saving a reference or toggling corrections never grants sharing consent",async ()=>{
  const p=panel();
  await settle();
  assert.match(p.shadow.innerHTML,/data-op="askSharing"/);
  assert.match(p.shadow.innerHTML,/data-op="reference"/);
  p.click("reference","301");
  await settle();
  assert.match(p.shadow.innerHTML,/data-op="unpin"/);
  p.click("off");
  await settle();
  assert.equal(p.history.sharing,false);
  p.click("askSharing");
  assert.equal(p.history.sharing,false);
  p.dialog.yes.onclick();
  await settle();
  assert.equal(p.history.enabled,false);
  assert.match(p.shadow.innerHTML,/공유 끄기/);
  p.click("declineSharing");
  await settle();
  assert.equal(p.history.sharing || p.history.shareTiles,false);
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


test("the dialog recovers after a missed ready event, hidden launch and failed bridge read",async ()=>{
  const p=panel({prompt:true,unmounted:true,failRead:true});
  p.document.hidden=true;
  await p.events.pageshow();
  assert.equal(p.calls.length,0);
  p.document.hidden=false;
  await p.events.visibilitychange();
  assert.equal(p.dialog,undefined);
  p.events.retry();
  await Promise.all([p.ready(),p.events.focus()]);
  assert.equal(p.dialog.open,true);
  assert.deepEqual(p.calls.map(([op])=>op),["needsConsent","needsConsent"]);
  p.dialog.no.onclick();
  await settle();
  await p.events.focus();
  assert.equal(p.dialog,undefined);
  assert.equal(p.calls.length,3);
});

test("a stalled first native read cannot suppress the dialog for the session",async ()=>{
  const p=panel({prompt:true,unmounted:true,hang:true});
  const reading=p.ready();
  p.events.timeout();
  await reading;
  p.events.retry();
  await settle();
  assert.equal(p.dialog.open,true);
});
