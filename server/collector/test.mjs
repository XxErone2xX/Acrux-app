import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { DatabaseSync } from "node:sqlite";
import { test } from "node:test";
import { Store } from "./store.mjs";
import { validBatch } from "./schema.mjs";
import { collector } from "./service.mjs";

const id = () => randomUUID().replaceAll("-", "");
const sample = (changes = {}) => ({
  id: id(), os: "android", build: 117, policy: "fixed-v2", visual: "reference",
  goal: "fish", result: "cast", legs: 4, plannedMs: 2000, elapsedMs: 2075,
  samples: 10, changes: 1, deltaMs: 75, directionMilli: 1000, errorMs: 150,
  confidenceMilli: 1000, ...changes,
});
const candidate = () => ({ id: id(), tiles: [{ from: [0, 1], to: [1, 1], height: 1 }] });
const batch = (...results) => ({ schema: 1, results });

function temp(t) {
  const path = mkdtempSync(join(tmpdir(), "acrux-collector-test-"));
  t.after(() => rmSync(path, { recursive: true, force: true }));
  return path;
}

test("the existing opt-in summaries and separate coordinates are accepted", () => {
  for (const os of ["android", "linux", "windows", "macos"]) {
    const record = sample({ os, shortcut: { corners: 1, backtracks: 0, savedMs: 130 } });
    assert.ok(validBatch(batch(record, sample({ policy: "fixed-v1", result: "failure" }))));
  }
  const entry = candidate();
  assert.ok(validBatch(batch(entry), true));
  assert.ok(!validBatch(batch(entry)));
  assert.ok(!validBatch(batch(sample()), true));
});

test("only measured attempts and known rejection counts can accompany a result", () => {
  const timing = { checkedLegs: 1, attempts: 2, rejected: { needFrames: 1 } };
  const measured = sample({ timing });
  const unchanged = { changes: 0, deltaMs: 0, directionMilli: 0, errorMs: 0, confidenceMilli: 0 };
  const empty = { checkedLegs: 0, attempts: 0, rejected: {} };
  const missing = { checkedLegs: 1, attempts: 1, rejected: { noReference: 1 } };
  assert.ok(validBatch(batch(sample(), measured, sample({ ...unchanged, timing: missing, visual: "noReference" }),
    sample({ ...unchanged, timing: empty, visual: "off", samples: 0 }))));
  for (const patch of [
    null, [], {}, { ...timing, frames: [1] }, { ...timing, checkedLegs: 0 },
    { ...timing, checkedLegs: 5 }, { ...timing, attempts: 1 }, { ...timing, attempts: 2.5 },
    { ...timing, attempts: 4, rejected: { stale: 3 } }, { ...timing, rejected: [] },
    { ...timing, rejected: { x: 1 } }, { ...timing, rejected: { stale: -1, needFrames: 2 } },
    { ...timing, rejected: { noReference: 1 } }, { ...timing, rejected: { weakMatch: "1" } },
  ]) assert.equal(validBatch(batch(sample({ timing: patch }))), false);
  assert.equal(validBatch(batch(sample({ timing, policy: "fixed-v1" }))), false);
  assert.ok(validBatch(batch(sample({ policy: "fixed-v1" }), sample(), measured,
    sample({ policy: "phase-v1", timing }))));
  assert.equal(validBatch(batch(sample({ policy: "phase-v1" }))), false);
  assert.equal(validBatch(batch(sample({ policy: "phase-v1", timing: { ...timing, frames: [] } }))), false);
  assert.equal(validBatch(batch(sample({ policy: "phase-v2", timing }))), false);
  assert.equal(validBatch(batch(sample({ ...unchanged, timing: missing, visual: "off", samples: 0 }))), false);
  const full = batch(...Array.from({ length: 8 }, () => sample({
    timing: { checkedLegs: 4, attempts: 9, rejected: { needFrames: 1, stale: 1, needPairs: 1,
      weakMatch: 1, ambiguous: 1, localChange: 1, belowThreshold: 1, inconsistent: 1 } },
    shortcut: { corners: 1, backtracks: 2, savedMs: 90 },
  })));
  assert.ok(validBatch(full));
  assert.ok(Buffer.byteLength(JSON.stringify(full)) <= 8192);
});

test("extra fields, inconsistent metrics, non-neighbours and malformed batches are rejected", () => {
  for (const patch of [{ screenshot: [] }, { user: 2 }, { coords: [1, 2] }, { id: "abc" },
    { visual: "off" }, { result: "unknown" }, { goal: "shop" }, { samples: 513 },
    { deltaMs: 101 }, { changes: 0 }, { shortcut: { corners: 1, backtracks: 0, savedMs: 12, x: 3 } }]) {
    assert.equal(validBatch(batch(sample(), sample(patch))), false);
  }
  for (const patch of [{ height: 3 }, { from: [5, 6] }, { to: [1, 2, 3] }, { key: 1 }]) {
    const c = candidate();
    Object.assign(c.tiles[0], patch);
    assert.equal(validBatch(batch(c), true), false);
  }
  const a = sample();
  for (const invalid of [null, {}, batch(), batch(a, a), batch(...Array.from({ length: 9 }, () => sample())),
    { ...batch(a), extra: true }, { ...batch(a), schema: 2 }]) {
    assert.equal(validBatch(invalid), false);
  }
});

test("POST receipts survive restarts, stores are separate, and HTTP cannot read them", async t => {
  const dir = temp(t);
  const r = sample({ timing: { checkedLegs: 1, attempts: 2, rejected: { stale: 1 } } }), c = candidate();
  const received = [];
  for (let round = 0; round < 2; ++round) {
    const server = collector(dir).listen(0, "127.0.0.1");
    try {
      await once(server, "listening");
      const api = "http://127.0.0.1:" + server.address().port + "/api/";
      for (const [name, record] of [["route-results", r], ["tile-candidates", c]]) {
        const url = api + name;
        const post = (body, type = "application/json") => fetch(url, {
          method: "POST", body, headers: { "content-type": type, "cf-connecting-ip": "192.0.2.99" },
        });
        assert.equal((await fetch(url)).status, 405);
        assert.equal((await fetch(url + "?after=0")).status, 404);
        assert.equal((await post("{}","text/plain")).status, 415);
        assert.equal((await post("[")).status, 400);
        assert.equal((await post("a".repeat(8193))).status, 413);
        assert.equal((await post(JSON.stringify(batch(record, {extra: true})))).status, 400);
        const response = await post(JSON.stringify(batch(record)));
        assert.equal(response.status, 200);
        assert.deepEqual(await response.json(), { schema: 1, accepted: 1, ids: [record.id] });
        received.push(record.id);
      }
    } finally {
      await new Promise(resolve => server.close(resolve));
    }
    if (round === 0) {
      r.result = "failure";
      c.tiles[0].height = 2;
    }
  }
  assert.equal(received.length, 4);
  for (const [name, expected] of [["route-results", "cast"], ["tile-candidates", 1]]) {
    const db = new DatabaseSync(join(dir, name + ".sqlite"), { readOnly: true });
    const rows = db.prepare("SELECT * FROM samples").all();
    db.close();
    assert.equal(rows.length, 1);
    assert.ok(!JSON.stringify(rows).includes("192.0.2.99"));
    const data = JSON.parse(rows[0].payload);
    assert.equal(data.result ?? data.tiles[0].height, expected);
    assert.ok(!("id" in data));
  }
});

test("a failed batch leaves no partial samples and can be retried", t => {
  const db = new Store(temp(t), "atomic");
  try {
    const s = sample();
    assert.throws(() => db.add([s, { id: null }], "k"));
    assert.equal(db.db.prepare("SELECT count(*) AS n FROM samples").get().n, 0);
    assert.ok(db.add([s], "k"));
  } finally { db.close(); }
});

test("source limit resets, idle retention expires, and only the newest 50,000 rows remain", t => {
  const db = new Store(temp(t), "bounded");
  try {
    const now = Date.now();
    const chunk = Array.from({ length: 8 }, () => sample());
    for (let i = 0; i < 15; i++) assert.ok(db.add(chunk, "a", now));
    assert.equal(db.add(chunk, "a", now), false);
    assert.ok(db.add(chunk, "b", now));
    assert.ok(db.add(chunk, "a", now + 600_000));
    db.db.exec(`WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50000)
      INSERT INTO samples(event,expires_day,payload) SELECT 'fixture-'||i,999999,'{}' FROM n`);
    assert.ok(db.add([sample()], "a", now + 600_000));
    const count = () => db.db.prepare("SELECT COUNT(*) AS n FROM samples").get().n;
    assert.equal(count(), 50000);
    db.prune(now + 91 * 86400_000);
    assert.equal(count(), 49999);
  } finally { db.close(); }
});

const detail = (patch = {}) => ({ id:id(), os:"linux", build:123, policy:"phase-v1", visual:"noReference",
  goal:"shop", end:"interrupted", stop:"deadline", elapsedMs:900, plannedMs:1500,
  size:[1920,1080], legs:2, startedLeg:1, lowContrast:1, sizeChanged:0,
  path:[[1,900000,0,-7200000,0,-1,false],[2,1500000,-4800000,-7200000,-1,0,true]],
  frames:[[20,[15,0,0,0],[4294967295,0,0,0]]], attempts:1, checks:[[1,620,"noReference",0]], ...patch });
const packet = r => ({schema:2,results:[r]});

test("details accept typed route and contrast data only on the route endpoint", () => {
  const d = detail();
  assert.ok(validBatch(packet(d)));
  assert.ok(validBatch(packet(detail({end:"unknown",stop:null}))));
  assert.ok(validBatch(packet(detail({end:"cancelled",stop:null,visual:"off",frames:[],attempts:0,checks:[],lowContrast:0}))));
  assert.equal(validBatch(packet(d),true),false);
  assert.equal(validBatch(batch(d)),false);
  assert.equal(validBatch({schema:2,results:[d,d]}),false);
  for (const invalid of [
    { image:"png" }, { chat:"text" }, { user:"id" }, { key:"route" }, { goal:"user-place" },
    { end:"success" }, { stop:"message" }, { startedLeg:3 }, { size:[1,2,3] }, { size:[0,2] },
    { path:[d.path[1],d.path[0]] }, { path:[d.path[0],[2,1500000,2400000001,0,1,1,true]] },
    { visual:"off" }, { frames:[d.frames[0],d.frames[0]] }, { frames:[[1,[0,0,0,1],[4294967295,0,0,0]]] },
    { frames:[[0,[0,0,0,0],[0,0,0,0]]] }, { frames:[...d.frames,"text"] }, { frames:Array(513).fill(null) },
    { attempts:2 }, { checks:[[1,5,"noReference",1]] }, { checks:[[1,5,"message",0]] },
  ]) assert.equal(validBatch(packet(detail(invalid))),false);
});

test("large probe submissions receive a matching ID after commit and stay out of outcome labels", async t => {
  const dir=temp(t);
  const server=collector(dir).listen(0,"127.0.0.1");
  await once(server,"listening");
  try {
    const frames=Array.from({length:512},(_,i)=>[i*150,Array(4).fill(4294967295),Array(4).fill(4294967295)]);
    const d=detail({frames, plannedMs:80000, path:[detail().path[0],[2,80000000,0,0,0,1,false]]});
    const post=body=>fetch("http://127.0.0.1:"+server.address().port+"/api/route-results",
      {method:"POST",body,headers:{"Content-Type":"application/json"}});
    const payload=JSON.stringify(packet(d));
    assert.ok(Buffer.byteLength(payload)>8192);
    for (let i=0;i<2;i++) assert.deepEqual(await (await post(payload)).json(),{schema:2,accepted:1,ids:[d.id]});
    assert.equal((await post("x".repeat(96*1024+1))).status,413);
    assert.equal((await post(JSON.stringify(packet({...d,chat:"x"})))).status,400);
    for (const name of ["route-results","tile-candidates","route-details"]) {
      const db=new DatabaseSync(join(dir,name+".sqlite"),{readOnly:true});
      try {
        assert.equal(db.prepare("SELECT count(*) n FROM samples").get().n,name==="route-details"?1:0);
      } finally {db.close();}
    }
  } finally { await new Promise(resolve=>server.close(resolve)); }
});
