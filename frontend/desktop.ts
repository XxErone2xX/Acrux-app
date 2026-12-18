import { invoke } from "@tauri-apps/api/core";
import { cancelDiscord, discordState, linkDiscord, unlinkDiscord } from "./discord";
import { biomeStatus } from "./biome";
import defaults from "./desktop-defaults.json";
import { control, macroAction, status, type FeatureName, type Status, type Tuning } from "./engine";

const key = "acrux.main-port.preferences";
type Bag = Record<string, unknown>;
type Position = [number, number];
type Place = "fish" | "sell";
type Waypoint = { pos: Position | null; time: number | null };
type Location = { name: string; feat: string; key: string; points: Waypoint[] };
type Movement = Bag & { places: Location[] };
interface Config extends Bag {
  macro_on: boolean;
  mfish: Bag;
  base: Bag;
  move: Movement;
}

function normalize(source: unknown): Config {
  const data = source && typeof source === "object" && !Array.isArray(source) ? source as Bag : {};
  const config = { ...structuredClone(defaults), ...structuredClone(data), macro_on: false } as Config;
  for (const [key, fallback] of Object.entries(defaults)) {
    if (fallback && typeof fallback === "object" && !Array.isArray(fallback)) {
      const value = data[key];
      config[key] = { ...structuredClone(fallback), ...(value && typeof value === "object" && !Array.isArray(value) ? structuredClone(value) : {}) };
    }
  }
  const pop = config.mpop as Bag;
  pop.templates = { ...structuredClone(defaults.mpop.templates), ...pop.templates as Bag };
  const biome = config.biome as Bag;
  if (!biome.safe_v2) Object.assign(biome, { safe_mode: true, safe_v2: true });
  biome.safe_mode = !!biome.safe_mode;
  if (!Array.isArray(config.move.places)) config.move.places = [];
  for (const [key, name, feat, count] of [
    ["fish_spot", "낚시 장소", "mfish", 1], ["sell_spot", "물고기 판매 장소", "mfish", 1],
    ["craft_spot", "포션 제작 장소", "mcraft", 2], ["match_spot", "메모리 매치 장소", "mmatch", 1],
  ] as const) {
    if (!config.move.places.some(place => place?.key === key)) config.move.places.push({ key, name, feat, points: Array.from({ length: count }, () => ({ pos: null, time: null })) });
  }
  return config;
}

function load(): Config {
  try { return normalize(JSON.parse(localStorage.getItem(key) ?? "{}")); }
  catch { return normalize({}); }
}

const config = load();
const saved = () => ({ config: structuredClone(config) });
const persist = () => localStorage.setItem(key, JSON.stringify({ ...config, macro_on: false }));
const stopped = ["stopped", "중지됨"];
const tuningKeys = {
  bite_max: "biteSeconds",
  lead_ms: "leadMs",
  target_pct: "targetPercent",
  click_gap_ms: "clickGapMs",
  cast_retry: "castRetries",
} as const satisfies Record<string, keyof Tuning>;

let announcedBuild = "";
let updateNotice: HTMLElement | undefined;
function showUpdate(build: string) {
  if (build === announcedBuild || !/^[a-f0-9]{40}$/i.test(build)) return;
  announcedBuild = build;
  updateNotice?.remove();
  const card = document.createElement("aside");
  card.className = "card alpha-update";
  card.setAttribute("role", "status");
  const title = document.createElement("h3");
  title.textContent = "새 버전이 있습니다";
  const revision = document.createElement("small");
  revision.textContent = `Alpha · ${build.slice(0, 7)}`;
  title.append(revision);
  const hint = document.createElement("p");
  hint.className = "hint";
  hint.textContent = "매크로는 계속 실행됩니다. 앱을 닫고 다시 열면 자동으로 업데이트합니다.";
  const actions = document.createElement("div");
  actions.className = "confirm-btns";
  const close = document.createElement("button");
  close.type = "button";
  close.className = "btn ghost";
  close.textContent = "닫기";
  close.addEventListener("click", () => card.remove());
  const open = document.createElement("button");
  open.type = "button";
  open.className = "btn";
  open.textContent = "릴리스 보기";
  open.addEventListener("click", async () => {
    try { await invoke("desktop_link", { site: "update" }); }
    catch (error) { reportError(String(error)); }
  });
  actions.append(close, open);
  card.append(title, hint, actions);
  document.body.append(card);
  updateNotice = card;
}

function applyStatus(s: Status) {
  if (s.updateAvailable) showUpdate(s.updateAvailable);
  config.macro_on = s.macroRunning === true;
  if (!pendingConfigSaves) desiredMacro = config.macro_on;
  routeVersion = s.routesVersion ?? routeVersion;
  const positions = s.positions;
  if (positions) Object.assign(config.mfish, {
    panel_region: positions.panel,
    reel_region: positions.reel,
    fish_btn: positions.fish,
    bar_region: positions.bar,
  });
  if (positions) for (const [ui, native] of [["result_region", "result"], ["close_pos", "close"], ["title_pos", "title"]] as const) {
    if (positions[native] != null) config.mfish[ui] = positions[native];
  }
  for (const [ui, rust] of Object.entries(tuningKeys)) config.mfish[ui] = s.tuning[rust];
}

function reportError(message: string) {
  window.dispatchEvent(new CustomEvent("acrux-desktop-error", { detail: message }));
}

let loaded: Promise<void> | undefined;
async function loadNativeConfig() {
  if (!loaded) loaded = (async () => {
    const native = await invoke<Bag>("macro_settings");
    if (!native || typeof native !== "object" || Array.isArray(native)) throw new Error("저장된 설정을 읽지 못했습니다.");
    Object.assign(config, normalize(native));
    persist();
  })().catch(error => { loaded = undefined; throw error; });
  return loaded;
}

let configSaves = Promise.resolve();
let macroRevision = 0;
let desiredMacro = false;
let pendingConfigSaves = 0;
async function syncMacro(revision: number) {
  const current = await status();
  if (revision !== macroRevision || !desiredMacro) return;
  if (current.phase === "calibrating") throw new Error("자동 보정을 마친 뒤 시작하세요.");
  if (!current.macroRunning) {
    await configureDesktop();
    if (revision !== macroRevision || !desiredMacro) return;
    const ready = await status();
    if (revision !== macroRevision || !desiredMacro) return;
    const started = await macroAction("start", {}, ready.generation);
    if (revision !== macroRevision || !desiredMacro) applyStatus(await macroAction("stop"));
    else applyStatus(started);
  } else {
    applyStatus(current);
  }
}

async function configureDesktop() {
  await invoke("desktop_navigation");
}

function placeAt(index: number): Place {
  switch (config.move.places[index]?.key) {
    case "fish_spot": return "fish";
    case "sell_spot": return "sell";
    default: throw new Error("낚시 장소와 판매 장소의 이동을 지원합니다.");
  }
}

let measuring: { place: number; point: number } | undefined;
let pickingWaypoint = false;
async function moveTask(task: string) {
  await configureDesktop();
  await invoke("desktop_task", { task });
  return { ok: true };
}

async function waypoint(payload: Bag, measure: boolean) {
  const i = Number(payload.place);
  const j = Number(payload.point);
  const place = placeAt(i);
  const point = config.move.places[i]?.points[j];
  const version = routeVersion;
  if (!point) return { error: "지점을 찾을 수 없습니다." };
  const fromBase = payload.from_base !== false;
  if (measure) {
    await configureDesktop();
    await invoke("desktop_waypoint", { place, index: j, measure: true, fromBase });
    measuring = { place: i, point: j };
    return { ok: true };
  }
  pickingWaypoint = true;
  try {
    if (fromBase) {
      await configureDesktop();
      await invoke("desktop_waypoint", { place, index: j, measure: false, fromBase });
      let s: Status;
      do {
        await new Promise(resolve => setTimeout(resolve, 250));
        s = await status();
      } while (s.phase === "moving" && pickingWaypoint);
      if (!pickingWaypoint || s.message !== "이동 동작이 끝났습니다.") return { error: s.message };
    }
    const pos = await showGameFrame("point");
    const current = config.move.places[i]?.points[j];
    if (current !== point) return { error: "지점 목록이 바뀌었습니다. 다시 지정하세요." };
    const move = structuredClone(config.move);
    move.places[i].points[j] = { ...point, pos, time: null };
    const applied = await setConfig({ move }, version);
    if ("error" in applied) return applied;
    return { move: structuredClone(config.move) };
  } finally {
    pickingWaypoint = false;
  }
}

async function setConfig(patch: Bag, editPlaces?: number) {
  if (!patch || typeof patch !== "object" || Array.isArray(patch)) return { ...saved(), error: "저장할 설정을 확인하세요." };
  if ("macro_on" in patch) desiredMacro = patch.macro_on === true;
  const revision = ++macroRevision;
  if (patch.macro_on === false) {
    config.macro_on = false;
    pickingWaypoint = false;
    await invoke("desktop_cancel_pick");
    applyStatus(await macroAction("stop"));
    persist();
  }
  pendingConfigSaves++;
  const save = configSaves.then(async () => {
    await loadNativeConfig();
    const next = normalize({ ...structuredClone(config), ...structuredClone(patch),
      move: { ...config.move, ...(patch.move as Partial<Movement> | undefined) } });
    const current = await status();
    if (current.phase !== "idle" || current.macroRunning) await macroAction("stop");
    // Native validation, profile persistence and engine tuning form one transaction.
    const native = await invoke<Config>("save_macro_settings", { config: next, editPlaces });
    Object.assign(config, normalize(native));
    if (revision === macroRevision && desiredMacro) {
      await syncMacro(revision);
    }
    applyStatus(await status());
    persist();
    return saved();
  });
  configSaves = save.then(() => undefined, () => undefined);
  try { return await save; }
  catch (error) {
    if (revision === macroRevision) { desiredMacro = false; config.macro_on = false; }
    persist();
    const message = error instanceof Error ? error.message : String(error);
    reportError(message);
    return { ...saved(), error: message };
  } finally { pendingConfigSaves--; }
}

const calibrations = new Map<string, FeatureName>();
async function runFeatureAction(name: string, payload: Bag) {
  if (name.endsWith("_stop")) {
    applyStatus(await macroAction(name, payload));
    return { ok: true };
  }
  await configSaves;
  await loadNativeConfig();
  await configureDesktop();
  const current = await status();
  const next = await macroAction(name, payload, current.generation);
  applyStatus(next);
  const feature = next.featureStatuses?.[name.split("_")[0] as FeatureName];
  return { ok: true, ...(typeof feature?.name === "string" ? { name: feature.name } : {}) };
}

async function autoCalibrate(name: string, feature: FeatureName) {
  if (calibrations.has(name)) {
    applyStatus(await macroAction(`${feature}_stop`));
    return { error: "자동 보정 취소 중" };
  }
  calibrations.set(name, feature);
  try {
    await configSaves;
    await loadNativeConfig();
    const before = await status();
    let s = await macroAction(name, {}, before.generation);
    applyStatus(s);
    const deadline = Date.now() + 180_000;
    while (s.featureStatuses?.[feature]?.running) {
      if (Date.now() >= deadline) {
        applyStatus(await macroAction(`${feature}_stop`));
        return { error: "자동 보정 대기 시간이 지났습니다." };
      }
      await new Promise(resolve => setTimeout(resolve, 250));
      s = await status();
      applyStatus(s);
    }
    const completed = s.featureStatuses?.[feature];
    if (!completed) return { error: "자동 보정 상태를 읽지 못했습니다." };
    if (completed.error) return { error: completed.error };
    if (!(Number(completed.completedAt) > Number(before.featureStatuses?.[feature]?.completedAt ?? 0))) return { error: completed.msg || "자동 보정이 완료되지 않았습니다." };
    const native = normalize(await invoke<Config>("macro_settings"));
    // Keep unrelated edits made while calibration was running.
    config[feature] = native[feature] as Bag;
    if (name === "sell_autocal") config.base = native.base;
    persist();
    return { [feature]: structuredClone(config[feature]), ...(name === "sell_autocal" ? { base: structuredClone(config.base) } : {}) };
  } finally {
    calibrations.delete(name);
  }
}

function snapshotPixels(buffer: ArrayBuffer) {
  if (!(buffer instanceof ArrayBuffer) || buffer.byteLength < 8) throw new Error("게임 화면을 읽지 못했습니다.");
  const view = new DataView(buffer), width = view.getUint32(0, true), height = view.getUint32(4, true);
  const size = width * height * 4;
  if (width < 1 || height < 1 || width > 16384 || height > 16384 || size > 256 * 1024 * 1024 || buffer.byteLength !== size + 8) throw new Error("게임 화면 크기가 올바르지 않습니다.");
  return { width, height, pixels: new Uint8ClampedArray(buffer, 8) };
}

type Region = [number, number, number, number];
let cancelFrame: (() => void) | undefined;
function showGameFrame(): Promise<void>;
function showGameFrame(mode: "point", label?: string): Promise<Position>;
function showGameFrame(mode: "region", label?: string, notice?: boolean): Promise<Region>;
async function showGameFrame(mode?: "point" | "region", label?: string, notice = false): Promise<Position | Region | void> {
  if (cancelFrame) throw new Error("열려 있는 게임 화면을 먼저 닫아 주세요.");
  let cancelled = false;
  cancelFrame = () => { cancelled = true; };
  const cancelMessage = "지정을 취소했습니다.";
  const dialog = document.createElement("dialog");
  try {
    const image = snapshotPixels(await invoke<ArrayBuffer>("desktop_snapshot"));
    if (cancelled) throw new Error(cancelMessage);
    dialog.className = "card frame-picker";
    const header = document.createElement("div"); header.className = "frame-head";
    const title = document.createElement("h3");
    title.textContent = mode === "region" ? "영역 지정" : mode === "point" ? "위치 지정" : "게임 화면 확인";
    dialog.setAttribute("aria-label", title.textContent);
    const hint = document.createElement("p"); hint.className = "hint";
    hint.textContent = notice ? "게임 오른쪽에 Cannot Fish 또는 Auto Crafted 알림이 뜨는 영역 전체를 드래그하세요."
      : mode === "region" ? "캡처 화면에서 지정할 영역을 드래그하세요."
      : mode === "point" ? "캡처 화면에서 지정할 위치를 클릭하세요."
      : "캡처한 화면입니다. 게임은 별도 Roblox 창에서 직접 조작합니다.";
    const shot = document.createElement("div"); shot.className = mode ? "frame-shot picking" : "frame-shot";
    const canvas = document.createElement("canvas"); canvas.width = image.width; canvas.height = image.height;
    canvas.setAttribute("aria-label", "캡처한 Roblox 화면");
    const context = canvas.getContext("2d");
    if (!context) throw new Error("게임 화면을 표시하지 못했습니다.");
    context.putImageData(new ImageData(image.pixels, image.width, image.height), 0, 0);
    const close = document.createElement("button"); close.type = "button"; close.className = "btn ghost"; close.textContent = mode ? "취소" : "닫기";
    header.append(title);
    if (label) {
      const target = document.createElement("span"); target.textContent = label;
      header.append(target);
    }
    header.append(close); shot.append(canvas); dialog.append(header, hint, shot);
    let finish: (value?: Position | Region) => void;
    const selection = new Promise<Position | Region | undefined>(resolve => { finish = resolve; });
    let removed = false;
    const remove = (value?: Position | Region) => {
      if (removed) return;
      removed = true; cancelFrame = undefined;
      dialog.close(); dialog.remove(); finish(value);
    };
    const cancel = () => remove();
    cancelFrame = cancel;
    close.addEventListener("click", cancel); dialog.addEventListener("close", cancel);
    dialog.addEventListener("cancel", event => { event.preventDefault(); cancel(); });
    if (mode) bindFrameSelection(canvas, shot, mode, remove);
    document.body.append(dialog); dialog.showModal(); close.focus();
    if (!mode) return;
    const result = await selection;
    if (!result) throw new Error(cancelMessage);
    return result;
  } catch (error) {
    if (!cancelled && !dialog.open) dialog.remove();
    cancelFrame = undefined;
    throw error;
  }
}

function bindFrameSelection(canvas: HTMLCanvasElement, shot: HTMLElement, mode: "point" | "region",
                            finish: (value: Position | Region) => void) {
  const mark = document.createElement("span"); mark.className = "frame-selection"; mark.hidden = true;
  shot.append(mark);
  let start: { id: number; pos: Position } | undefined;
  const clamp = (v: number) => Math.max(0, Math.min(1, v));
  const at = (event: PointerEvent): Position => {
    const r = canvas.getBoundingClientRect();
    return [clamp((event.clientX - r.left) / r.width), clamp((event.clientY - r.top) / r.height)];
  };
  const region = ([x, y]: Position, [a, b]: Position): Region =>
    [Math.min(x, a), Math.min(y, b), Math.max(x, a), Math.max(y, b)];
  canvas.addEventListener("pointerdown", event => {
    if (event.button !== 0 || start) return;
    event.preventDefault();
    canvas.setPointerCapture(event.pointerId);
    start = { id: event.pointerId, pos: at(event) };
  });
  canvas.addEventListener("pointermove", event => {
    if (mode !== "region" || start?.id !== event.pointerId) return;
    const [l, t, r, b] = region(start.pos, at(event));
    mark.hidden = false;
    Object.assign(mark.style, { left: l * 100 + "%", top: t * 100 + "%", width: (r-l) * 100 + "%", height: (b-t) * 100 + "%" });
  });
  canvas.addEventListener("pointerup", event => {
    if (start?.id !== event.pointerId) return;
    const rect = region(start.pos, at(event));
    start = undefined; mark.hidden = true;
    if (mode === "point") finish(at(event));
    else if ((rect[2] - rect[0]) * canvas.width >= 1 && (rect[3] - rect[1]) * canvas.height >= 1) finish(rect);
  });
  canvas.addEventListener("lostpointercapture", () => { start = undefined; mark.hidden = true; });
}

let connectionState: HTMLElement | undefined;
function updateConnection(s: Status) {
  if (connectionState) connectionState.textContent = s.connectionMessage || (s.gameAvailable ? "게임 창이 연결됐습니다." : "실행 중인 Roblox 창을 기다립니다.");
}

function addConnectionRow() {
  const section = document.querySelector('.sec[data-sec="mf-base"]');
  if (!section) return;
  const card = document.createElement("div"); card.className = "card";
  const heading = document.createElement("b"); heading.textContent = "게임 연결";
  const hint = document.createElement("p"); hint.className = "hint"; hint.textContent = "Roblox는 별도 창에서 직접 조작합니다. 화면 확인으로 캡처를 확인할 수 있습니다.";
  connectionState = document.createElement("p"); connectionState.className = "hint"; connectionState.setAttribute("role", "status"); connectionState.textContent = "실행 중인 Roblox 창을 기다립니다.";
  const buttons = document.createElement("div"); buttons.className = "confirm-btns";
  for (const [title, action] of [["게임 열기", "open_game"], ["화면 확인", "game_view"]]) {
    const button = document.createElement("button"); button.type = "button"; button.className = "btn ghost"; button.textContent = title;
    button.addEventListener("click", async () => {
      button.disabled = true;
      try { const result = await desktopApi(action, {}); if ("error" in result) reportError(String(result.error)); }
      finally { button.disabled = false; }
    });
    buttons.append(button);
  }
  card.append(heading, hint, connectionState, buttons);
  const trigger = document.getElementById("robloxState");
  if (!trigger) return;
  const dialog = document.createElement("dialog"); dialog.className = "card";
  const close = document.createElement("button"); close.type = "button"; close.className = "btn ghost"; close.textContent = "닫기";
  close.addEventListener("click", () => dialog.close());
  dialog.append(card, close); document.body.append(dialog);
  trigger.setAttribute("role", "button"); trigger.tabIndex = 0;
  trigger.title = "게임 열기 · 화면 확인";
  trigger.addEventListener("click", () => dialog.showModal());
  trigger.addEventListener("keydown", e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); dialog.showModal(); } });
}

let routeVersion = 0;
let notes: { at: number; value: Bag } | undefined;
async function readPlaces() {
  const r = await invoke<{ move: Movement; routes_version: number }>("desktop_places");
  if (r.routes_version >= routeVersion) { routeVersion = r.routes_version; config.move = r.move; }
  return r;
}
const openedAt = Date.now() / 1000;
function statusLabel(s: Status) {
  if (s.settingsError) return ["error", s.settingsError];
  return s.macroRunning || s.phase !== "idle" ? ["flux", s.message || "실행 중"] : stopped;
}
async function installSelectedMod(): Promise<Bag> {
  const input = document.createElement("input");
  input.type = "file"; input.accept = ".acxm,.zip"; input.hidden = true;
  document.body.append(input);
  try {
    const file = await new Promise<File | undefined>((resolve, reject) => {
      input.addEventListener("change", () => resolve(input.files?.[0]), { once: true });
      input.addEventListener("cancel", () => resolve(undefined), { once: true });
      try { input.click(); } catch (error) { reject(error); }
    });
    if (!file) return { cancel: true };
    if (file.size > 6 * 1024 * 1024) throw new Error("모드 파일이 너무 큽니다.");
    return await invoke<Bag>("mods_install", new Uint8Array(await file.arrayBuffer()));
  } finally { input.remove(); }
}

async function desktopApi(name: string, payload: Bag) {
  try { return await request(name, payload); }
  catch (error) { return { error: error instanceof Error ? error.message : String(error) }; }
}

async function request(name: string, payload: Bag) {
  switch (name) {
    case "state": {
      const failures: string[] = [];
      try { await loadNativeConfig(); } catch (error) { failures.push(String(error)); }
      const [current, biome, online, mods] = await Promise.allSettled([status(), biomeStatus(), invoke<{ share: boolean }>("online_status"), invoke<{ mods: Bag[] }>("mods_list")]);
      if (mods.status === "rejected") failures.push(String(mods.reason));
      if (current.status === "fulfilled") { applyStatus(current.value); updateConnection(current.value); }
      else failures.push(String(current.reason));
      if (biome.status === "rejected") failures.push(String(biome.reason));
      if (online.status === "fulfilled") config.online_share = online.value.share;
      else failures.push(String(online.reason));
      if (failures.length) reportError(failures.join(" · "));
      const live = current.status === "fulfilled" ? current.value : undefined;
      return { ...saved(), version: live?.version ?? "개발 버전", alphaBuild: live?.alphaBuild,
        status: live ? statusLabel(live) : stopped, armed: false, mods: mods.status === "fulfilled" ? mods.value.mods : [] };
    }
    case "poll": {
      const s = await status(Math.max(0, Math.trunc(Number(payload.since) || 0)));
      const [biome, online] = await Promise.allSettled([biomeStatus(), invoke<{ online: number | null }>("online_status")]);
      updateConnection(s);
      applyStatus(s);
      if (measuring && s.measuredSeconds !== null) {
        const move = structuredClone(config.move), point = move.places[measuring.place]?.points[measuring.point];
        if (point) { point.time = Math.round(s.measuredSeconds * 100) / 100; await setConfig({ move }, routeVersion); }
        measuring = undefined;
      }
      if (s.phase === "idle") measuring = undefined;
      const move = {
        running: s.phase === "moving" || s.phase === "selling",
        msg: s.message, routes_version: s.routesVersion,
        measuring: measuring && s.measuringElapsed !== null ? { ...measuring, since: Date.now() / 1000 - s.measuringElapsed } : null,
        recording: s.recording ? { place: s.recording.place, since: Date.now() / 1000 - s.recording.elapsed } : null,
      };
      const stats = (value: Status["stats"]) => ({ fish_success: value.success, fish_junk: value.junk, fish_fail: value.fail, fish_full: value.full });
      const bio = biome.status === "fulfilled" ? biome.value : undefined;
      return {
        biome: bio ? {
          current: bio.current, history: bio.history, owner: bio.owner, log: bio.watching,
          job: bio.job, safe: bio.safe, safe_left: bio.safeLeft, held: bio.held,
        } : null,
        online: online.status === "fulfilled" ? online.value.online : null, online_on: online.status === "fulfilled",
        seq: s.logSeq, logs: s.logs ?? [], status: statusLabel(s),
        roblox: s.gameAvailable, macro_on: s.macroRunning, move,
        crash: s.recoveryLeft == null ? null : { left: s.recoveryLeft },
        play: { running: s.returning, msg: s.message },
        ret: { running: s.returning && !s.playOnly, msg: s.message },
        ...s.featureStatuses,
        mfish: { ...s.featureStatuses?.mfish, stats: s.stats },
        stats: { session: { ...s.featureStats?.session, ...stats(s.stats) }, all: { ...s.featureStats?.all, ...stats(s.totals) }, since: s.featureStats?.since, started: openedAt },
      };
    }
    case "discord_state": return discordState();
    case "discord_login": return linkDiscord();
    case "discord_cancel": return cancelDiscord();
    case "discord_logout": return unlinkDiscord();
    case "ret_test": {
      await configSaves;
      const result = await invoke<{ ok: boolean; why: string }>("desktop_return_private");
      const errors: Record<string, string> = {
        no_link: "복귀에 사용할 Roblox 비공개 서버 링크를 입력하세요.",
        play_pos: "복귀 테스트 전에 Play와 Click to skip 위치를 지정하세요.",
        busy: "실행 중인 작업이 끝난 뒤 다시 시도하세요.",
        returning: "이미 비공개 서버로 복귀 중입니다.",
      };
      return result.ok ? result : { error: errors[result.why] ?? "비공개 서버로 복귀하지 못했습니다." };
    }
    case "open_game": {
      const current = await invoke<Status>("desktop_open_game"); updateConnection(current); return { ok: true };
    }
    case "game_view":
      await showGameFrame(); return { ok: true };
    case "webhook_test":
      await invoke("biome_test");
      return { queued: true };
    case "set_config":
      return setConfig(payload.patch as Bag);
    case "mpop_test": case "mitem_test": case "mblood_test":
    case "mmerch_check": case "mmerch_buy_test": case "mcraft_test": case "mmatch_test":
    case "mpop_stop": case "mitem_stop": case "mblood_stop": case "mfish_stop":
    case "mmerch_stop": case "mcraft_stop": case "mmatch_stop":
      return runFeatureAction(name, payload);
    case "sell_autocal":
      return autoCalibrate(name, "mfish");
    case "mmerch_autocal":
      return autoCalibrate(name, "mmerch");
    case "mcraft_autocal":
      return autoCalibrate(name, "mcraft");
    case "mmatch_autocal": case "mmatch_boardcal":
      return autoCalibrate(name, "mmatch");
    case "mfish_autocal": {
      const current = await status();
      if (current.phase === "calibrating") {
        await control("stop");
        return { error: "자동 보정 취소" };
      }
      await control("calibrate", current.generation);
      let s: Status;
      do {
        await new Promise(resolve => setTimeout(resolve, 250));
        s = await status();
      } while (s.phase === "calibrating");
      if (!s.calibrated || s.message !== "자동 보정 완료") return { error: s.message };
      applyStatus(s);
      config.mfish.cal_win = true;
      const applied = await setConfig({ mfish: structuredClone(config.mfish) });
      if ("error" in applied) return applied;
      return { mfish: { ...config.mfish }, done: "낚시 대기 창 · 미니게임 창" };
    }
    case "move_base":
      return moveTask("base");
    case "move_base_rev":
      return moveTask("baseRev");
    case "move_place":
      await configSaves; await loadNativeConfig(); await configureDesktop();
      await invoke("desktop_move_place", { place: Number(payload.place) });
      return { ok: true };
    case "move_record":
      await configSaves; await loadNativeConfig(); await configureDesktop();
      await invoke("desktop_record", { place: Number(payload.place) });
      return { ok: true };
    case "move_route_clear": {
      await configSaves; await loadNativeConfig();
      await invoke("desktop_route_clear", { place: Number(payload.place) });
      Object.assign(config, normalize(await invoke("macro_settings"))); persist();
      return { move: structuredClone(config.move) };
    }
    case "sell_test":
      return moveTask("sell");
    case "move_pick":
      return waypoint(payload, false);
    case "move_test":
      return waypoint(payload, true);
    case "move_get":
      await configSaves; return readPlaces();
    case "move_edit_place": {
      await configSaves;
      const r = await invoke<{ move: Movement; routes_version: number; error?: string }>("desktop_edit_place", {
        action: payload.action, feat: payload.feat, place: payload.place, name: payload.name, version: payload.routes_version,
      });
      if (r.routes_version >= routeVersion) { routeVersion = r.routes_version; config.move = r.move; }
      return r;
    }
    case "move_arrive":
      await invoke("desktop_arrive");
      return { ok: true };
    case "move_stop":
      measuring = undefined;
      pickingWaypoint = false;
      cancelFrame?.();
      await invoke("desktop_cancel_pick");
      await control("stop");
      return { ok: true };
    case "pick_cancel":
      cancelFrame?.();
      if (pickingWaypoint) await control("stop");
      pickingWaypoint = false;
      await invoke("desktop_cancel_pick");
      return {};
    case "mpos_point": case "mpos_region": {
      const feat = String(payload.feat);
      const key = String(payload.key);
      if (!["base", "mfish", "mmerch", "mcraft", "mmatch"].includes(feat) || !/^[a-z_]+$/.test(key)) {
        return { error: "저장할 위치를 확인하세요." };
      }
      await configSaves; await loadNativeConfig();
      const label = typeof payload.label === "string" ? payload.label : undefined;
      const pos = name === "mpos_region" ? await showGameFrame("region", label, key === "notice_region") : await showGameFrame("point", label);
      const group = structuredClone(config[feat]) as Bag;
      group[key] = pos;
      const applied = await setConfig({ [feat]: group });
      if ("error" in applied) return applied;
      return { [feat]: structuredClone(config[feat]), pos };
    }
    case "play_pos": case "move_quest_pick": {
      await configSaves; await loadNativeConfig();
      const feat = name === "play_pos" ? "play" : "move";
      const key = feat === "play" ? payload.which === "play" ? "pos" : payload.which === "skip" ? "skip_pos" : "" : "quest_exit_pos";
      if (!key) return { error: "저장할 위치를 확인하세요." };
      const pos = await showGameFrame("point", feat === "play" ? key === "pos" ? "Play" : "Click to skip" : undefined);
      const group = { ...(config[feat] as Bag), [key]: pos };
      const applied = await setConfig({ [feat]: group });
      if ("error" in applied) return applied;
      return { [feat]: structuredClone(config[feat]), pos };
    }
    case "mods_list": return invoke<Bag>("mods_list");
    case "mods_store": return invoke<Bag>("mods_store", { page: Number(payload.page) || 1, q: String(payload.q ?? "") });
    case "mods_install": return installSelectedMod();
    case "mods_remove": return invoke<Bag>("mods_remove", { id: payload.id });
    case "mods_get": return invoke<Bag>("mods_get", { id: payload.id, modId: payload.mod_id });
    case "mods_toggle": {
      const id = String(payload.id);
      if (!/^[a-z][a-z0-9_]{1,30}$/.test(id)) return { error: "모드 ID를 확인하세요." };
      await configSaves; await loadNativeConfig();
      const flags = (config.mods ?? {}) as Bag;
      const result = await setConfig({ mods: { ...flags, [id]: { enabled: payload.on === true } } });
      return "error" in result ? result : invoke<Bag>("mods_list");
    }
    case "mfish_check": case "mpop_ocr_test": case "ocr_info":
      return invoke<Bag>("desktop_diagnostic", { kind: name });
    case "mpop_default": {
      const biome = String(payload.biome).toUpperCase();
      const templates: Bag = defaults.mpop.templates;
      if (!Object.hasOwn(templates, biome)) return { error: "알 수 없는 바이옴입니다." };
      const template = structuredClone(templates[biome]);
      const group = config.mpop as Bag;
      const applied = await setConfig({ mpop: { ...group, templates: { ...(group.templates as Bag), [biome]: template } } });
      return "error" in applied ? applied : { template };
    }
    case "open_web": case "open_mod_post": case "open_folder": case "mods_folder": case "restart": case "ret_join":
      await invoke("desktop_link", {
        site: name === "open_web" ? payload.site : ({open_mod_post:"post",open_folder:"folder",mods_folder:"mods",restart:"restart",ret_join:"join"} as Record<string,string>)[name], id: payload.id,
      });
      return { ok: true };
    case "changelog":
      if (!notes || payload.refresh || Date.now() - notes.at >= 600_000)
        notes = { value: await invoke<Bag>("desktop_release_notes"), at: Date.now() };
      return notes.value;
    case "play_test":
      await configSaves; await invoke("desktop_play_test"); return { ok: true };
    case "uninstall":
      await invoke("clear_desktop_install"); return { ok: true };
    case "crash_cancel":
      await invoke("cancel_recovery"); return { ok: true };
    case "play_stop":
      applyStatus(await control("stop")); return { ok: true };
    default: {
      const error = "알 수 없는 앱 동작입니다.";
      reportError(error);
      return { error };
    }
  }
}

function openDesktop() {
  const desktopWindow = window as Window & { acruxDesktopApi?: typeof desktopApi };
  desktopWindow.acruxDesktopApi = desktopApi;
  const script = document.createElement("script");
  script.src = new URL("app.js", location.href).href;
  script.addEventListener("load", addConnectionRow);
  document.body.append(script);
}

type Startup = { phase: "checking" | "downloading" | "verifying" | "opening" | "starting" | "ready"; run: number; percent: number };
async function startup() {
  const locale = config.lang || navigator.language;
  const lang = String(locale).slice(0, 2);
  const translations = {
    ko: ["업데이트 확인 중", "새 버전 다운로드 중", "파일 확인 중", "새 버전 시작 중", "시작 중", "이번에는 건너뛰기"],
    en: ["Checking for updates", "Downloading update", "Verifying files", "Opening new version", "Starting", "Skip this time"],
    ja: ["更新を確認中", "新しいバージョンをダウンロード中", "ファイルを確認中", "新しいバージョンを起動中", "起動中", "今回はスキップ"],
  };
  const labels = translations[lang === "ja" || lang === "en" ? lang : "ko"];
  const panel = document.createElement("section");
  panel.className = "alpha-startup";
  const brand = document.createElement("strong"); brand.textContent = "Acrux macro";
  const message = document.createElement("p"); message.setAttribute("role", "status");
  const meter = document.createElement("progress"); meter.max = 100;
  const skip = document.createElement("button"); skip.className = "btn ghost"; skip.textContent = labels[5];
  let skipping = false;
  skip.addEventListener("click", () => { skipping = true; skip.disabled = true; });
  panel.append(brand, message, meter, skip);
  document.body.append(panel);
  const index = { checking: 0, downloading: 1, verifying: 2, opening: 3, starting: 4 };
  message.textContent = labels[0];
  try {
    for (;;) {
      const { phase, run, percent } = await invoke<Startup>("desktop_update_status", { skip: skipping });
      if (phase === "ready") break;
      const suffix = run ? " · #" + run : "";
      message.textContent = labels[index[phase]] + suffix + (phase === "downloading" ? " · " + percent + "%" : "");
      skip.hidden = phase === "opening" || phase === "starting";
      if (phase === "downloading") meter.value = percent;
      else meter.removeAttribute("value");
      await new Promise(resolve => setTimeout(resolve, 150));
    }
  } catch (error) {
    // A lost IPC reply must not leave the user on the launch screen.
    await invoke("desktop_update_status", { skip: true }).catch(() => {});
    reportError(String(error));
  } finally {
    panel.remove();
  }
  openDesktop();
}

if ("__TAURI_INTERNALS__" in window) void startup();
else openDesktop();
