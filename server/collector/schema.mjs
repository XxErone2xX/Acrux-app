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
  if (body?.schema === 2) {
    return !tiles && Object.keys(body).length === 2 && tuple(body.results, 1) && validDetail(body.results[0]);
  }
  return body?.schema === 1 && Object.keys(body).length === 2 && Array.isArray(body.results)
    && body.results.length >= 1 && body.results.length <= 8 && body.results.every(tiles ? validTiles : validResult)
    && new Set(body.results.map(r => r.id)).size === body.results.length;
}

// Schema 2 uses the same intake URL, but is never a labelled training result.
// Match a result only by its random, single-trip event ID. A tile submission
// has a separate namespace and cannot stand in for a trip.
const int = (x, min, max) => Number.isSafeInteger(x) && x >= min && x <= max;
const tuple = (v, length) => Array.isArray(v) && v.length === length;
const word = n => int(n, 0, 0xffffffff);
const detailKeys = ["id", "os", "policy", "build", "goal", "visual", "end", "stop", "elapsedMs",
  "plannedMs", "size", "legs", "startedLeg", "path", "frames", "attempts", "checks", "lowContrast", "sizeChanged"];

function validDetail(r) {
  if (!r || Object.keys(r).length !== detailKeys.length || !detailKeys.every(k => Object.hasOwn(r, k))
      || !validId(r.id) || !allowed.os.includes(r.os) || r.policy !== "phase-v1" || !word(r.build)
      || !allowed.goal.includes(r.goal) || !allowed.visual.includes(r.visual)
      || !["unknown", "cancelled", "interrupted"].includes(r.end)
      || ![null, "input", "target", "stall", "deadline"].includes(r.stop)
      || (r.end === "unknown" && r.stop !== null)
      || !int(r.plannedMs, 0, 450000) || !int(r.elapsedMs, 0, 600000)
      || !tuple(r.size, 2) || !r.size.every(n => int(n, 1, 65535))
      || !int(r.legs, 1, 4096) || !int(r.startedLeg, 0, r.legs)
      || !word(r.lowContrast) || !word(r.sizeChanged)
      || !tuple(r.path, Math.min(r.legs, 512)) || !int(r.attempts, 0, 3 * r.legs)
      || !tuple(r.checks, Math.min(r.attempts, 128))
      || !Array.isArray(r.frames) || r.frames.length > 512
      || (r.visual === "off" && (r.frames.length || r.attempts || r.lowContrast || r.sizeChanged))) return false;

  let leg = 0, us = 0, started = !r.startedLeg;
  for (const point of r.path) {
    if (!tuple(point, 7)) return false;
    const [index, deadline, x, y, dx, dy, jump] = point;
    if (!int(index, leg + 1, r.legs) || !int(deadline, us + 1, 450000000)
        || !int(x, -2400000000, 2400000000) || !int(y, -2400000000, 2400000000)
        || !int(dx, -1, 1) || !int(dy, -1, 1) || typeof jump !== "boolean") return false;
    if (r.startedLeg === index) started = true;
    leg = index;
    us = deadline;
  }
  if (!started || r.path[0][0] !== 1 || leg !== r.legs || Math.floor(us / 1000) !== r.plannedMs) return false;

  let prev = -150;
  for (const frame of r.frames) {
    if (!tuple(frame, 3)) return false;
    const [ms, signs, mask] = frame;
    if (!int(ms, prev + 150, r.plannedMs) || !tuple(signs, 4) || !tuple(mask, 4)
        || !signs.every(word) || !mask.every(word) || signs.some((bits, i) => bits & ~mask[i])) return false;
    let sites = 0;
    for (let i = 0; i < 2; ++i) {
      for (let bits = mask[i] | mask[i + 2]; bits; bits &= bits - 1) ++sites;
    }
    if (sites < 22) return false;
    prev = ms;
  }
  let lastLeg = 1;
  for (const check of r.checks) {
    if (!tuple(check, 4)) return false;
    const [index, ms, reason, delta] = check;
    if (!int(index, lastLeg, r.legs) || !int(ms, 0, 600000)
        || (reason === null ? !int(delta, -100000, 100000) : !rejectionKeys.includes(reason) || delta !== 0)
        || (r.visual === "noReference") !== (reason === "noReference")) return false;
    lastLeg = index;
  }
  return true;
}
