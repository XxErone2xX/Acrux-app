// Schema 1 from the original Acrux route-results contract. No free-text fields.
const ranges = {
  build: [0, 4294967295], legs: [1, 4096], plannedMs: [0, 450000], elapsedMs: [0, 600000],
  samples: [0, 512], changes: [0, 4096], deltaMs: [-36000, 36000],
  directionMilli: [-1000, 1000], errorMs: [0, 680], confidenceMilli: [0, 1000],
};
const allowed = {
  os: ["windows", "linux", "macos", "android"], policy: ["fixed-v1", "fixed-v2", "phase-v1"],
  visual: ["off", "noReference", "reference"], goal: ["fish", "shop", "place"],
  result: ["cast", "dialog", "success", "failure"],
};

function validShortcut(value, plannedMs) {
  if (!value || typeof value !== "object" || Array.isArray(value) || Object.keys(value).length !== 3) return false;
  const {backtracks, corners, savedMs} = value;
  return Number.isSafeInteger(backtracks) && backtracks >= 0
    && Number.isSafeInteger(corners) && corners >= 0
    && backtracks + corners > 0 && backtracks + corners <= 4095
    && Number.isSafeInteger(savedMs) && savedMs >= 1 && plannedMs + savedMs <= 450000;
}

const validId = id => typeof id === "string" && /^[a-f0-9]{12}4[a-f0-9]{3}[89ab][a-f0-9]{15}$/.test(id);

export const rejectionKeys = ["noReference", "needFrames", "stale", "needPairs", "weakMatch",
  "ambiguous", "localChange", "belowThreshold", "inconsistent"];

// Older tickets have no timing object. Never infer zero attempts from them.
function validTiming({ timing, policy, visual, legs, samples, changes }) {
  if (policy === "fixed-v1" || !timing || typeof timing !== "object" || Array.isArray(timing)
      || Object.keys(timing).length !== 3) return false;
  const { checkedLegs, attempts, rejected } = timing;
  if (!Number.isSafeInteger(checkedLegs) || checkedLegs < changes || checkedLegs > legs
      || !Number.isSafeInteger(attempts) || attempts < checkedLegs
      || attempts > Math.min(3 * checkedLegs, checkedLegs + samples)
      || !rejected || typeof rejected !== "object" || Array.isArray(rejected)) return false;
  let total = changes;
  for (const [reason, count] of Object.entries(rejected)) {
    if (!rejectionKeys.includes(reason) || !Number.isSafeInteger(count) || count < 1 || count > attempts) return false;
    total += count;
  }
  if (total !== attempts) return false;
  if (visual === "off") return attempts === 0;
  if (visual === "noReference") return attempts === checkedLegs && attempts === (rejected.noReference ?? 0);
  return !Object.hasOwn(rejected, "noReference");
}

function validResult(r) {
  if (!r || typeof r !== "object" || Array.isArray(r)
      || Object.keys(r).length !== 1 + Object.keys(ranges).length + Object.keys(allowed).length
        + Number(Object.hasOwn(r,"shortcut")) + Number(Object.hasOwn(r,"timing"))
      || !validId(r.id)) return false;
  for (const [key, [low, high]] of Object.entries(ranges)) {
    if (!Number.isSafeInteger(r[key]) || r[key] < low || r[key] > high) return false;
  }
  for (const [key, values] of Object.entries(allowed)) {
    if (!values.includes(r[key])) return false;
  }
  if (Object.hasOwn(r,"shortcut") && !validShortcut(r.shortcut, r.plannedMs)) return false;
  if ((r.policy === "phase-v1" || Object.hasOwn(r,"timing")) && !validTiming(r)) return false;
  if ((r.result === "cast" && r.goal !== "fish") || (r.result === "dialog" && r.goal !== "shop")) return false;
  if (r.visual === "off" && r.samples !== 0) return false;
  if (r.changes === 0) return !r.deltaMs && !r.errorMs && !r.confidenceMilli && !r.directionMilli;
  return r.visual === "reference" && r.samples >= 2 && r.changes <= r.legs
    && r.errorMs >= 65 && r.confidenceMilli > 0
    && Math.abs(r.deltaMs) <= Math.min(100 * r.changes, Math.ceil(r.plannedMs * 0.08));
}

const cell = pair => Array.isArray(pair) && pair.length === 2
  && pair.every(n => Number.isSafeInteger(n) && Math.abs(n) <= 2400);

function validTiles(r) {
  if (!r || !validId(r.id) || Object.keys(r).length !== 2 || !Array.isArray(r.tiles)
      || r.tiles.length < 1 || r.tiles.length > 8) return false;
  let previous;
  for (const t of r.tiles) {
    if (!t || Object.keys(t).length !== 3 || !cell(t.from) || !cell(t.to)
        || ![0, 1, 2].includes(t.height)
        || Math.max(...t.from.map((n,i) => Math.abs(n - t.to[i]))) !== 1) return false;
    // Strict coordinate order excludes duplicates and preserves no traversal order.
    const key = [...t.from, ...t.to];
    if (previous) {
      const i = key.findIndex((n,j) => n !== previous[j]);
      if (i < 0 || key[i] < previous[i]) return false;
    }
    previous = key;
  }
  return true;
}

export function validBatch(body, tiles = false) {
  return body?.schema === 1 && Object.keys(body).length === 2 && Array.isArray(body.results)
    && body.results.length >= 1 && body.results.length <= 8 && body.results.every(tiles ? validTiles : validResult)
    && new Set(body.results.map(r => r.id)).size === body.results.length;
}
