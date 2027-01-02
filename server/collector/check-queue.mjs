// Exercise the actual Rust worker against disposable, loopback-only stores.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { collector } from "./service.mjs";

const dir = mkdtempSync(join(tmpdir(), "acrux-queue-"));
const server = collector(dir);
try {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const child = spawn("cargo", ["test", "--offline", "--manifest-path", "src-tauri/Cargo.toml", "--lib",
    "trail::learning::tests::pending_receipts_end_to_end", "--", "--ignored", "--exact"], {
    cwd: new URL("../../", import.meta.url),
    env: { ...process.env, ACRUX_TEST_COLLECTOR_PORT: String(server.address().port), NO_PROXY: "127.0.0.1" },
    stdio: "inherit",
  });
  const [code] = await once(child, "exit");
  assert.equal(code, 0);
  for (const name of ["route-results", "tile-candidates", "route-details"]) {
    const db = new DatabaseSync(join(dir, name + ".sqlite"), { readOnly: true });
    try {
      const { n } = db.prepare("SELECT count(*) AS n FROM samples").get();
      assert.equal(n, name === "route-details" ? 3 : 18);
      if (name === "route-details") {
        const rows = db.prepare("SELECT event, payload FROM samples ORDER BY seq").all();
        const details = rows.map(row => JSON.parse(row.payload));
        assert.deepEqual(details.map(r=>r.end), ["unknown","interrupted","cancelled"]);
        assert.equal(details[0].path.length,3);
        assert.equal(details[0].frames.length,5);
        const outcomes = new DatabaseSync(join(dir,"route-results.sqlite"), {readOnly:true});
        try {
          const result=outcomes.prepare("SELECT json_extract(payload,'$.result') AS result FROM samples WHERE event=?");
          assert.equal(result.get(rows[0].event).result,"failure");
          for (const row of rows.slice(1)) assert.equal(result.get(row.event),undefined);
        } finally { outcomes.close(); }
      }
      if (name === "route-results") {
        const row = db.prepare(`SELECT count(json_extract(payload,'$.timing')) AS measured,
          sum(json_extract(payload,'$.timing.attempts')) AS attempts,
          sum(json_extract(payload,'$.timing.rejected.noReference')) AS missing FROM samples`).get();
        assert.equal(row.measured, 17);
        assert.equal(row.attempts, 17);
        assert.equal(row.missing, 17);
        const policies = db.prepare(`SELECT json_extract(payload,'$.policy') AS policy,
          count(*) AS n FROM samples GROUP BY policy`).all();
        assert.deepEqual(Object.fromEntries(policies.map(r => [r.policy, r.n])),
          { "fixed-v1": 1, "fixed-v2": 1, "phase-v1": 16 });
      }
      console.log(name, n, "unique submissions");
    } finally { db.close(); }
  }
} finally {
  if (server.listening) await new Promise(resolve => server.close(resolve));
  rmSync(dir, { recursive: true, force: true });
}
