// Local, read-only totals. Never open an HTTP query interface for samples.
import { homedir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

function totals(name, sql) {
  const path = join(homedir(), ".local", "share", "acrux-collector", name + ".sqlite");
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    db.exec("PRAGMA busy_timeout = 2000");
    return db.prepare(sql).get();
  } finally {
    db.close();
  }
}

const runs = totals("route-results", `SELECT count(*) AS n,
  count(*) FILTER (WHERE json_extract(payload,'$.result') IN ('cast','dialog')) AS automatic,
  count(*) FILTER (WHERE json_extract(payload,'$.result') = 'success') AS success,
  count(*) FILTER (WHERE json_extract(payload,'$.result') = 'failure') AS failure
  FROM samples`);
const tiles = totals("tile-candidates", `SELECT count(*) AS n,
  coalesce(sum(json_array_length(payload,'$.tiles')),0) AS candidates FROM samples`);
console.log(`이동 결과 ${runs.n}건 (자동 확인 ${runs.automatic}, 사용자 성공 ${runs.success}, 사용자 실패 ${runs.failure})`);
console.log(`타일 후보 ${tiles.candidates}개 (${tiles.n}묶음)`);
