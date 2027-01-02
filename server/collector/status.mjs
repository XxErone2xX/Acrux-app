// Local, read-only totals. Never open an HTTP query interface for samples.
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { rejectionKeys } from "./schema.mjs";

function totals(name, sql) {
  const path = join(homedir(), ".local", "share", "acrux-collector", name + ".sqlite");
  if (name === "route-details" && !existsSync(path)) return null;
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
  count(*) FILTER (WHERE json_extract(payload,'$.result') = 'failure') AS failure,
  count(json_extract(payload,'$.timing')) AS measured,
  count(*) FILTER (WHERE json_extract(payload,'$.policy') = 'phase-v1') AS phase,
  count(*) FILTER (WHERE json_extract(payload,'$.policy') = 'phase-v1'
    AND json_extract(payload,'$.visual') = 'reference') AS phaseReference,
  count(*) FILTER (WHERE json_extract(payload,'$.policy') = 'phase-v1'
    AND json_extract(payload,'$.changes') > 0) AS phaseChanged,
  sum(json_extract(payload,'$.timing.checkedLegs')) AS checked,
  sum(json_extract(payload,'$.timing.attempts')) AS attempts,
  sum(json_extract(payload,'$.changes')) FILTER (WHERE json_type(payload,'$.timing') = 'object') AS applied,
  ${rejectionKeys.map(key => `sum(json_extract(payload,'$.timing.rejected.${key}')) AS ${key}`).join(", ")}
  FROM samples`);
const tiles = totals("tile-candidates", `SELECT count(*) AS n,
  coalesce(sum(json_array_length(payload,'$.tiles')),0) AS candidates FROM samples`);
console.log(`이동 결과 ${runs.n}건 (자동 확인 ${runs.automatic}, 사용자 성공 ${runs.success}, 사용자 실패 ${runs.failure})`);
console.log(`보정 판단 기록 ${runs.measured}건 (미측정 ${runs.n - runs.measured}건)`);
if (runs.phase) {
  console.log(`위상 보정 버전으로 걷기 ${runs.phase}건 · 기준 지정 ${runs.phaseReference}건 · 보정 적용 ${runs.phaseChanged}건`);
}
if (runs.measured) {
  console.log(`확인한 구간 ${runs.checked}개 · 시도 ${runs.attempts}회 · 적용 ${runs.applied}회`);
  const labels = {
    noReference: "기준 없음", needFrames: "연속 표본 부족", stale: "오래된 표본",
    needPairs: "비교 후보 부족", weakMatch: "낮은 유사도", ambiguous: "후보 간 차이 부족",
    localChange: "국소 변화", belowThreshold: "오차 기준 미달", inconsistent: "방향·시간 불일치",
  };
  for (const key of rejectionKeys) if (runs[key]) console.log(`  ${labels[key]} ${runs[key]}회`);
}
console.log(`타일 후보 ${tiles.candidates}개 (${tiles.n}묶음)`);
const details = totals("route-details", `SELECT count(*) AS n,
  count(*) FILTER (WHERE json_extract(payload,'$.end') = 'interrupted') AS stopped,
  count(*) FILTER (WHERE json_extract(payload,'$.end') = 'cancelled') AS cancelled,
  coalesce(sum(json_array_length(payload,'$.path')),0) AS points,
  coalesce(sum(json_array_length(payload,'$.frames')),0) AS frames FROM samples`);
if (details) console.log(`이동 상세 ${details.n}건 · 입력 중단 ${details.stopped}건 · 취소 ${details.cancelled}건 · 좌표 ${details.points}개 · 명암 표본 ${details.frames}개`);
