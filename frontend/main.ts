import { invoke } from "@tauri-apps/api/core";
import { cancelDiscord, discordState, linkDiscord, unlinkDiscord, type DiscordState } from "./discord";
import { control, saveTuning, status, type Status, type Stats, type Tuning } from "./engine";
import mobileDictionary from "../android/app/src/main/assets/i18n/mobile.tsv?raw";
import desktopDictionary from "../android/app/src/main/assets/i18n/pc.tsv?raw";

import { biomeStatus, saveBiome, defaultBiome, type BiomeStatus } from "./biome";
import { openFinder, type Destination } from "./finder";
import { onBackdrop, onSwipe, positionPage } from "./mobile-ui";

type Language = "ko" | "en" | "ja";
type Page = "home" | "move" | "bot" | "items" | "fish" | "biome" | "log" | "settings";
type Overlay = { visible: boolean; hideOnApp: boolean; alpha: number; debug: boolean; lang: Language };
type Setup = "guide" | "updateApp" | "itemMenu" | "serverMenu" | "biome" | "accessibility" | "capture" | "stopCapture" | "appInfo" | "donate" | "overlay";
type Reset = "reel" | "calibration" | "session" | "total" | "log";
type GuideId = "ready" | "fish" | "move" | "sell";

const translations = new Map<string, string[]>();
for (const dictionary of [desktopDictionary, mobileDictionary]) {
  for (const line of dictionary.split("\n")) {
    if (!line || line.startsWith("#")) continue;
    const [ko, ...other] = line.split("\t");
    translations.set(ko.replaceAll("\\n", "\n"), other.map(value => value.replaceAll("\\n", "\n")));
  }
}

function restore<T>(key: string, fallback: T): T {
  try { return JSON.parse(localStorage.getItem(key) ?? "null") ?? fallback; }
  catch { return fallback; }
}

const prefsKey = "acrux.mobile.overlay";
const detected = navigator.language.toLowerCase().split("-")[0];
let overlay = restore<Overlay>(prefsKey, {
  visible: true, hideOnApp: true, alpha: 90, debug: false,
  lang: detected === "en" || detected === "ja" ? detected : "ko",
});

function t(text: string) {
  if (overlay.lang === "ko") return text;
  return translations.get(text)?.[overlay.lang === "en" ? 0 : 1] || text;
}

function escape(text: string) {
  return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

const tr = (text: string) => escape(t(text));
const element = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const drawer = element<HTMLDialogElement>("drawer");
type Tab = [Page, string, string[]];
const featureTabs: readonly Tab[] = [
  ["home", "홈", ["자동 낚시 준비", "필수 권한", "상태"]],
  ["fish", "낚시", ["낚시 보정", "낚시 통계", "판매"]],
  ["move", "이동", ["길 기록", "길 공유", "저장된 위치 · 길"]],
  ["biome", "바이옴", ["바이옴 알림", "무선 디버깅 연결"]],
  ["items", "아이템 사용", ["아이템 추가", "위치"]],
  ["bot", "봇 명령어", ["서버 체크"]],
  ["log", "로그", ["최근 기록 (최대 300줄)"]],
];
const settingsTab: Tab = ["settings", "설정", ["조작 창", "언어", "업데이트"]];
const tabs = [...featureTabs, settingsTab];
interface NavigationOptions {
  useMove: boolean; useSell: boolean; resetWait: number; walkPercent: number; margin: number; sellMax: number; sellDelay: number;
}
interface NavigationState {
  options: NavigationOptions;
  positions: Record<string, [number, number]>;
  fish: number;
  sell: number;
}
const navigationDefaults: NavigationOptions = {
  useMove: false, useSell: false, resetWait: 3.5, walkPercent: 100, margin: .3, sellMax: 100, sellDelay: 0,
};
let nav: NavigationState = { options: navigationDefaults, positions: {}, fish: 0, sell: 0 };
const zero: Stats = { success: 0, junk: 0, fail: 0, full: 0 };
const pageMemory = new Map<Page, number>();
const tabKey = "acrux.mobile.tab";
const savedPage = restore<string>(tabKey, "home");
const lastPage = savedPage as Page;
let page: Page = tabs.some(([id]) => id === lastPage) ? lastPage : "home";
let current: Status | undefined;
let biome: BiomeStatus = { settings: defaultBiome, current: null, watching: false, stoppedOnExit: false, message: "꺼짐", logs: [], history: [], owner: "", job: null, safe: true, safeLeft: 60, held: null };
let transport = { connection: "off", testOutput: "", testUntil: 0, access: "off", quiet: false };
let online: { online: number | null; share: boolean } = { online: null, share: true };
let busy = false;
let biomeWrite: Promise<boolean> | undefined;
let request = 0;
let toastTimer = 0;

function message(text: string) {
  const toast = element("toast");
  toast.textContent = t(text);
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => { toast.hidden = true; }, 3000);
}

function recoveryLink(reason: string, source: string) {
  if (source.startsWith("edit:")) return ["설정 열기", "go:" + source.slice(5)];
  if (/접근성|캡처|방해 금지/.test(reason)) return ["필수 권한", "go:ready"];
  if (/판매 장소.*길/.test(reason)) return ["판매 장소 길 기록", "record:sell"];
  if (/낚시 장소.*길/.test(reason)) return ["낚시 장소 길 기록", "record:fish"];
  if (/조이스틱|스폰|점프|길을|경로/.test(reason)) return ["이동 설정", "resume:move"];
  if (/판매|대화 버튼/.test(reason)) return ["판매 설정", "resume:sell"];
  if (/낚시.*보정|낚시 버튼|릴링 영역/.test(reason)) return ["낚시 보정", "resume:fish"];
  if (/웹[후훅]|비공개 서버/.test(reason)) return ["바이옴 알림", "go:biome-macro"];
  if (/무선 디버깅|페어링/.test(reason)) return ["무선 디버깅 연결", "go:wireless"];
  if (source === "refresh") return ["다시 시도", "retry"];
  return ["로그", "go:recent"];
}

function showProblem(error: unknown, source = "") {
  const reason = String(error instanceof Error ? error.message : error)
    .replace(/^자동 낚시를 시작하려면 이동과 판매 설정을 마쳐 주세요\. /, "");
  if (guide) {
    setText("guide-error", t(reason));
    return;
  }
  const box = element("problem");
  if (!box.hidden && box.dataset.reason === reason && box.dataset.source === source) return;
  const [label, action] = recoveryLink(reason, source);
  box.dataset.reason = reason;
  box.dataset.source = source;
  box.innerHTML = `<p role="alert">${tr(reason)}</p>${button(label, action)}${button("닫기", "dismiss")}`;
  box.hidden = false;
}

function button(title: string, action: string, color = "muted", id = "") {
  return `<button type="button" class="button ${color}" data-action="${action}" ${id ? `id="${id}"` : ""}>${tr(title)}</button>`;
}

function card(id: string, title: string, body: string) {
  return `<section id="${id}" class="card" data-title="${tr(title)}"><h2>${tr(title)}</h2>${body}</section>`;
}

function text(body: string, size = 13, tone = "muted") {
  return `<p class="${tone}" style="font-size:${size}px">${tr(body)}</p>`;
}

function row(title: string, description: string, right: string, stateId = "") {
  return `<div class="row"><div><strong>${tr(title)}</strong><small>${tr(description)}</small>${stateId ? `<p id="${stateId}" class="muted"></p>` : ""}</div>${right}</div>`;
}

function numberInput(title: string, desc: string, key: keyof Tuning | "", value: number, min: number, max: number, step = 1) {
  const field = `<input type="number" aria-label="${tr(title)}" value="${value}" min="${min}" max="${max}" step="${step}" ${key ? `data-tuning="${key}"` : "disabled"}>`;
  return row(title, desc, field);
}

function toggle(title: string, data: string, value = false, disabled = false) {
  return `<label class="toggle"><span>${tr(title)}</span><input type="checkbox" ${data} ${value ? "checked" : ""} ${disabled ? "disabled" : ""}><i></i></label>`;
}

const guideNames: Record<GuideId, string> = {
  ready: "시작 준비", fish: "낚시 보정", move: "이동 설정", sell: "판매 설정",
};

function home() {
  return card("setup", "자동 낚시 준비",
    '<div id="setup-next" aria-live="polite"></div>'
    + `<div class="setup-steps">${Object.entries(guideNames).map(([id, name], i) =>
      `<button type="button" id="step-${id}" data-action="resume:${id}"><span>${i + 1}</span>${tr(name)}</button>`).join("")}</div>`
    + `<div class="shortcuts">${button("조작 창", "go:overlay-settings")}${button("바이옴 알림", "go:biome-macro")}${button("로그", "go:recent")}</div>`)
  + card("ready", "필수 권한",
    row("① 접근성 권한", "설정 → 접근성 → 설치된 앱에서 Acrux Mobile Alpha를 선택하세요.", button("켜기", "accessibility", "accent", "access-button"), "access-state")
    + `<button class="tip" data-action="appInfo">${tr("Android가 접근성 설정을 제한한 경우 · 알파 앱 정보 확인")}</button>`
    + row("② 화면 캡처", "게임 상태를 읽으려면 ‘전체 화면’을 선택하세요. 오류 보고는 설정에서 따로 켤 수 있습니다.", button("시작", "capture", "accent", "capture-button"), "capture-state")
    + row("③ 방해 금지 접근", "매크로를 시작할 때 방해 금지를 켜고 종료하면 원래 상태로 되돌립니다.", button("설정", "report:quiet", "accent", "quiet-button"), "quiet-state"))
  + card("state", "상태",
    '<p id="run-state" class="readout"></p><p id="cal-state" class="muted readout"></p>'
    + `<div class="buttons">${button("낚시 보정", "guide:fish")}${button("보정 초기화", "reset:calibration", "danger", "reset-cal")}</div>`)
  + card("how", "사용법",
    text("처음부터 다시 보려면 아래에서 안내를 선택하세요.")
    + `<div class="guide-buttons">${Object.entries(guideNames).map(([id, name]) => button(name, "guide:" + id)).join("")}</div>`)
  + card("donate", "후원", text("Acrux 가 도움이 됐다면 후원으로 응원해 주세요", 12)
    + `<div class="buttons">${button("후원하기", "donate", "gold")}</div>`);
}

function fishing() {
  const names = ["성공", "쓰레기", "실패", "성공률"];
  const stats = `<table><thead><tr><td></td><th>${tr("이번 실행")}</th><th>${tr("전체")}</th></tr></thead><tbody>${names.map((name, i) =>
    `<tr><th scope="row">${tr(name)}</th><td id="run-${i}"></td><td id="total-${i}"></td></tr>`).join("")}</tbody></table>`;
  const cfg = current?.tuning;
  return card("fishing-test", "낚시 테스트",
    text("보정된 위치에서 낚시 한 판만 실행합니다.", 12)
    + `<div class="buttons">${button("낚시 보정", "guide:fish")}${button("낚시 테스트", "fish-test", "accent")}</div>`)
  + card("statistics", "낚시 통계",
    stats + `<div class="buttons">${button("이번 실행 초기화", "reset:session")}${button("전체 초기화", "reset:total", "danger")}</div>`)
  + card("fishing-options", "세부 설정",
    numberInput("입질 최대 대기 (초)", "넘으면 Exit 후 다시 던짐 · 기본 60", "biteSeconds", cfg?.biteSeconds ?? 60, 5, 600)
    + numberInput("누르는 시간 (ms)", "릴링 때 한 번 누르는 시간 · 기본 30", "clickMs", cfg?.clickMs ?? 30, 5, 200)
    + toggle("릴링 때 미니게임 창 위쪽을 누름", 'data-tuning="tapAbove"', cfg?.tapAbove ?? true)
    + text("모바일은 미니게임 창 바로 아래가 Roll 버튼이라 위쪽 빈 화면 (캐릭터 쪽) 을 누름 · 끄면 창 아래를 누름", 12)
    + row("릴링 측정값", "터치가 화면에 보이기까지 걸리는 시간 · 미니게임 속도를 낚시할 때마다 자동으로 재서 맞춤", button("초기화", "reset:reel"), "reel-measurement")) + move();
}

const spawnFields: [keyof NavigationOptions, string, string, number, number, number][] = [
  ["resetWait", "리셋 후 대기", "기본 3.5", .5, 30, .1],
  ["walkPercent", "이동 거리 보정 (%)", "짧게 가면 높이고 지나치면 낮추세요. 중간 대기 시간은 그대로입니다.", 50, 150, .1],
  ["margin", "도착 뒤 여유", "길을 다 걸은 뒤 기다림 · 기본 0.3", 0, 5, .1],
];
const savedPlaces = [
  ["stick_edge", "조이스틱"], ["menu_btn", "로블록스 메뉴 버튼 (왼쪽 위)"],
  ["reset_btn", "캐릭터 재설정 버튼 (메뉴 안)"], ["reset_confirm", "재설정 확인 버튼"],
  ["jump_btn", "점프 버튼 (오른쪽 아래)"],
  ["talk_btn", "대화 버튼 (E)"], ["dialog_pos", "대화창 (판매)"], ["sell_fish_pos", "Sell Fish 버튼 (판매)"],
  ["first_fish_pos", "첫 번째 물고기 칸 (판매)"], ["sell_all_pos", "Sell All 버튼 (판매)"],
  ["confirm_sell_pos", "확인 Sell (판매)"], ["shop_close_pos", "상점 닫기 X (판매)"],
];
function navigationField(key: keyof NavigationOptions, name: string, desc: string, min: number, max: number, step: number) {
  return row(name, desc, `<input type="number" data-navigation="${key}" aria-label="${tr(name)}" value="${nav.options[key]}" min="${min}" max="${max}" step="${step}">`);
}
type ItemRule = { id:string; name:string; on:boolean; amount:number; trigger:string; min:number; biomes:string[]; only:string[]; not:string[] };
type ItemSettings = { enabled:boolean; closeInventory:boolean; matchThreshold:number; items:ItemRule[] };
let itemSettings: ItemSettings | undefined;
function itemPage() {
  if (!itemSettings) return card("item-state", "아이템 사용", text("불러오는 중…"));
  const cfg=itemSettings;
  const triggers=[["every","몇 분마다"],["biome","이 바이옴이 되면"],["biomeChange","바이옴이 바뀌면"],["start","시작할 때 한 번"]];
  const rows=cfg.items.map((it,i) => {
    const tag=(key:string) => `data-rule="${i}" data-field="${key}"`;
    const name=row("이름", "", `<input ${tag("name")} maxlength="80" value="${escape(it.name)}">`);
    const amount=row("개수", "", `<input type="number" ${tag("amount")} min="1" max="99999" value="${it.amount}">`);
    const when=row("언제", "", `<select ${tag("trigger")}>${triggers.map(([value,label])=>`<option value="${value}" ${value===it.trigger?"selected":""}>${tr(label)}</option>`).join("")}</select>`);
    const lists:[string,string,string[]][]=[["only","이 바이옴일 때만",it.only],["not","이 바이옴이 아닐 때만",it.not]];
    if(it.trigger==="biome") lists.unshift(["biomes","바이옴",it.biomes]);
    return '<div class="item-rule">'+toggle(it.name || "아이템",tag("on"),it.on)+name+amount+when
      +(it.trigger==="every"?row("간격 (분)", "", `<input type="number" step="0.1" min="0.1" max="10080" ${tag("min")} value="${it.min}">`):"")
      +lists.map(([key,label,values])=>row(label,"쉼표로 구분",`<input ${tag(key)} value="${escape(values.join(", "))}">`)).join("")
      +button("삭제","item-remove:"+i,"danger")+"</div>";
  }).join("");
  return card("item-state","아이템 사용",text("정한 때가 되면 인벤토리에서 아이템을 사용 · 혼자서 돌리거나, 켜 두면 자동 낚시 중에도 던지기 전에 같이 씀",12)
    +toggle("아이템 사용",'data-item-option="enabled"',cfg.enabled)+'<p id="item-result"></p>'
    +button("아이템 사용만 시작","item-run:start","accent")+button("지금 사용 테스트","item-run:test"))
    +card("item-list","아이템",rows+button("아이템 추가","item-add","accent"))
    +card("item-options","설정",toggle("다 쓰고 인벤토리 닫기",'data-item-option="closeInventory"',cfg.closeInventory)
      +row("이름 일치율 (%)","글자 읽기로 확인하는 기준 · 기본 70",`<input type="number" min="1" max="100" data-item-option="matchThreshold" value="${cfg.matchThreshold}">`))
    +card("item-pos","위치",'<pre id="item-positions"></pre>'+text("인벤토리 → Items 를 연 채로 게임에서 버튼 위치를 지정하세요.",12)+button("게임에서 위치 지정","itemMenu","accent"));
}
async function changeItems(edit:(cfg:ItemSettings)=>void) {
  if (!itemSettings) return;
  const cfg=structuredClone(itemSettings);
  edit(cfg);
  await invoke("save_mobile_items",{settings:cfg});
  itemSettings=cfg;
  renderPage();
}
function movementPage() {
  return card("movement-info", "스폰에서 출발",
    text("스폰을 원점으로 방향 전환과 점프를 기록합니다. 화면은 이동 시간을 보정하는 데만 쓰며, 길이 막혀 보여도 계속 이동합니다.", 13, "fg")
    + text("⚙ → [조이스틱]에서 화면 속 조이스틱을 찾고 [스폰]에서 재설정 버튼을 지정한 뒤 [길] → [길 기록]을 누르세요.", 12)
    + `<div class="buttons">` + button("이동 설정", "guide:move", "accent") + `</div>`)
    + card("movement-goal", "길 기록",
      text("스폰 재설정 후 패드가 나타나면 직접 걸어가세요. 목적지에서 ■로 멈춘 뒤 [도착]을 누르세요.", 13, "fg")
      + text("W 위 · A 왼쪽 · S 아래 · D 오른쪽. 한 번 눌러 이동하고 다시 눌러 멈춥니다. 가운데 ■는 이동 정지입니다.", 12)
      + text("스폰에서 카메라를 돌리지 말고 같은 방향과 속도로 출발하세요. 도감을 열 필요는 없습니다. [정지]를 누르면 기록이 취소됩니다.", 12)
      + '<p class="readout" id="movement-routes"></p>'
      + `<div class="buttons">${button("낚시 장소 길 기록", "record:fish")}${button("판매 장소 길 기록", "record:sell")}</div>`
      + text("스폰에서 1초간 걸은 거리를 8칸으로 기록합니다. 지형으로 저장한 이전 길은 한 번 다시 기록하세요. 다른 설정은 유지됩니다.", 12))
    + card("spawn", "스폰과 이동 거리", spawnFields.map(args => navigationField(...args)).join(""))
    + card("share-routes", "길 공유",
      text("같은 방향과 이동 속도로 출발하는 기기에 스폰 경로를 복사할 수 있습니다.", 12)
      + `<div class="buttons">${button("내 길 복사", "route:copy", "accent")}${button("길 붙여넣기", "route:paste")}</div>`)
    + card("places", "저장된 위치 · 길", '<pre id="saved-places"></pre>'
      + `<div class="buttons">${button("판매 위치와 낚시·판매 길 지우기", "route:clear", "danger")}</div>`)
    + '<acrux-route-learning id="route-history"></acrux-route-learning>';
}
const serverButtons = [["game_menu", "게임 메뉴 버튼"],["private_server_commands", "Private Server Commands"],["ps_menu_close", "게임 메뉴 X"],["ps_panel_close", "내 서버 관리창 X"]];
function botPage() {
  return card("server-check", "서버 체크", '<pre id="server-positions"></pre>'
    + text("게임에서 버튼 위치를 지정하세요.", 12)
    + button("게임에서 보정", "serverMenu", "accent"));
}
function move() {
  return card("movement", "이동 · 판매",
    text("시작하면 스폰에서 낚시 장소로 이동합니다. 가방이 가득 차면 스폰에서 판매 장소로 이동하고, 판매가 끝나면 다시 스폰에서 낚시 장소로 출발합니다.", 12)
    + `<div class="buttons">${button("이동 설정", "resume:move")}${button("판매 설정", "resume:sell")}
        ${button("길 기록", "go:movement-goal")}${button("길 공유", "go:share-routes")}${button("저장된 위치 · 길", "go:places")}</div>`)
  + card("sell", "판매", navigationField("sellMax", "판매 최대 종류", "한 번에 파는 최대 종류 수 · 기본 100", 1, 500, 1)
    + navigationField("sellDelay", "판매 클릭 추가 대기 (초)", "렉이 있으면 늘림 · 기본 0", 0, 5, .1));
}
function applyNavigation() {
  const labels = savedPlaces.map(([key, label]) => {
    const at = nav.positions[key];
    return at ? "✓ " + t(label) + "  " + at.map(value => value.toFixed(4)).join(", ") : "· " + t(label);
  });
  const paths = ([["fish", "낚시 장소 길"], ["sell", "판매 장소 길"]] as const)
    .map(([key, label]) => (nav[key] ? "✓ " : "· ") + t(label) + " · " +
      (nav[key] ? t("스폰 경로 · {0}구간").replace("{0}", String(nav[key])) : t("스폰 경로를 지정하세요")));
  setText("movement-routes", paths.join("\n"));
  labels.push(...paths);
  setText("saved-places", labels.join("\n"));
  for (const field of document.querySelectorAll<HTMLInputElement>("[data-navigation]")) {
    if (document.activeElement === field) continue;
    const value = nav.options[field.dataset.navigation as keyof NavigationOptions];
    if (field.type === "checkbox") field.checked = !!value;
    else field.value = String(value);
  }
}
function logs() {
  return card("recent", "기록", text("최근 기록 (최대 300줄)", 12)
    + `<pre id="records">${tr("아직 기록 없음")}</pre><div class="buttons">${button("기록 지우기", "reset:log")}</div>`) + (reports?.crash ? card("crash-log","크래시 기록",`<pre>${escape(reports.crash)}</pre>`+button("지우기","report:clearCrash")):"");
}

let discord: DiscordState = { linked: false, name: "", code: null, error: "" };

function applyDiscord() {
  const status = document.getElementById("discord-status");
  const button = document.querySelector<HTMLButtonElement>('[data-action="discord"]');
  if (!status || !button) return;
  status.textContent = discord.linked ? discord.name : discord.code
    ? `${t("연결 기다리는 중")} · ${discord.code.slice(0, 4)}-${discord.code.slice(4)}`
    : discord.error;
  button.textContent = t(discord.linked ? "연결 끊기" : discord.code ? "취소" : "디스코드 로그인");
}

interface Reports {autoUpdate:boolean; updateStatus:string; enabled:boolean; clip:boolean; quality:number; fps:number; wifiOnly:boolean; result:string; quiet:boolean; windowCapture:boolean; crash:string}
let reports:Reports|undefined;
const reportAction=(action:string, options:Partial<Reports>={})=>invoke<Reports>("mobile_report_options",{options:{action,...options}});
function reportCard(){
  if(!reports) return card("bug-report","버그 보고",text("불러오는 중…"));
  const select=(key:"quality"|"fps",options:[number,string][])=>`<select data-report="${key}">${options.map(([v,label])=>`<option value="${v}" ${reports![key]===v?"selected":""}>${tr(label)}</option>`).join("")}</select>`;
  return card("bug-report","버그 보고",text("오류가 나면 이 설정을 켠 뒤의 매크로 기록, 기기 모델, Android·앱 버전과 무작위 설치 번호를 Acrux에 보냅니다.",12)
    +toggle("버그가 나면 자동으로 보고",'data-report="enabled"',reports.enabled)
    +text(reports.windowCapture ? "오류 보고에는 Roblox 창의 스크린샷이 포함됩니다. 클립을 켜면 최근 최대 1분의 게임 영상도 보냅니다." : "이 Android 버전에서는 실행 기록만 보냅니다.",12)
    +toggle("최근 1분 클립도 같이 보내기",'data-report="clip"',reports.clip,!reports.windowCapture)
    +text("게임 화면을 포함하면 개발진이 보고와 미리보기 클립을 Discord에서도 볼 수 있습니다. 고화질 클립은 Acrux 웹사이트에 저장됩니다.",12)
    +row("클립 화질","",select("quality",[[0,"자동"],[1,"낮음 (가로 800)"],[2,"보통 (가로 1280)"],[3,"높음 (가로 1600)"],[4,"최고 (원본 · 최대 2560)"]]))
    +row("클립 FPS","",select("fps",[0,4,10,15,20,30].map(n=>[n,n ? n+"fps" : "자동"])))
    +toggle("고화질 클립은 와이파이에서만 보내기",'data-report="wifiOnly"',reports.wifiOnly)
    +button("지금 버그 신고","report:send","accent")+'<p id="report-result"></p>');
}
function displayVersion() {
  return (current?.version || "0.1.0") + (current?.alphaBuild ? " #" + current.alphaBuild : "");
}

function settings() {
  const version = displayVersion();
  const languages: [Language, string][] = [["ko", "한국어"], ["en", "English"], ["ja", "日本語"]];
  return card("update", "업데이트",
    row("Acrux Mobile Alpha V" + version, "제보할 때 버전 옆의 #빌드 번호를 함께 알려 주세요.", button("확인", "mobile-update", "accent"))
    + toggle("앱을 켤 때 자동으로 업데이트", 'id="auto-update"', reports?.autoUpdate ?? true)
    + '<p id="update-result" class="readout"></p>')
  + card("language", "언어",
    text("앱 언어 · 떠 있는 Acrux 창도 같이 바뀜", 12)
    + `<div class="buttons">${languages.map(([lang, title]) => `<button class="chip" data-action="lang:${lang}" aria-pressed="${lang === overlay.lang}">${title}</button>`).join("")}</div>`)
  + reportCard()
  + card("discord-link", "디스코드 연결",
    text("연결하면 디스코드 봇 (/상태 · /통계 · /로그) 으로 이 매크로를 볼 수 있음", 12) + '<p id="discord-status" class="readout"></p>'
    + `<div class="buttons">${button("디스코드 로그인", "discord", "accent")}</div>`)
  + card("overlay-settings", "조작 창",
    text("떠 있는 Acrux 창 · 어디든 잡고 끌면 움직임", 12)
    + text("게임에서 접기를 누르면 작은 창으로 바뀝니다. 조작 창을 끄면 실행 중인 매크로도 멈춥니다.", 12)
    + `<div class="buttons">${button(overlay.visible ? "조작 창 끄기" : "조작 창 켜기", "toggle-ui", overlay.visible ? "muted" : "accent")}</div>`
    + toggle("Acrux 앱을 볼 때는 숨기기", 'id="hide-on-app"', overlay.hideOnApp)
    + `<label class="opacity">${tr("조작 창 투명도")}<input id="opacity" type="range" min="40" max="100" value="${overlay.alpha}"></label>`
    + `<div class="buttons">${button("조작 창 위치 되돌리기", "reset-overlay")}</div>`)
  + card("quiet", "매크로 중 알림 끄기", text("매크로를 시작할 때 방해 금지를 켜고 종료하면 원래 상태로 되돌립니다.",12)+button(reports?.quiet?"방해 금지 접근 허용됨":"방해 금지 접근 허용","report:quiet"))
  + card("debug-settings", "디버깅 모드",
    `<label class="opacity">${tr("디버깅 모드")} · ${tr(overlay.debug ? "켜짐" : "꺼짐")}<input id="debug-mode" type="range" min="0" max="100" value="100"></label>`
    + text("슬라이더를 왼쪽 끝까지 밀면 디버깅 모드를 전환합니다.", 12))
  + card("info", "정보",
    text("사용자 수 집계: 켜져 있다는 신호만 보냄 (무작위 번호 · 개인 정보 없음)", 12)
    + text("Acrux Mobile Alpha V" + version, 13, "fg") + text("Made by 얼로니", 12));
}

function biomePage() {
  const cfg = biome.settings;
  return card("biome-status", "바이옴 매크로", '<p id="biome-state" class="readout"></p>'
    + '<div class="buttons">' + button("시작", "biome:start", "accent", "biome-start")
    + button("정지", "biome:stop", "danger", "biome-stop") + "</div>"
    + text("서버 이탈이 확인되면 모든 매크로와 자동 복귀가 멈춥니다. 등록된 웹후크마다 macro stop을 한 번 보냅니다.", 12))
  + card("wireless", "무선 디버깅 연결",
    text("로블록스 로그로 바이옴을 읽으려면 로그를 읽을 권한이 필요해요. 안드로이드의 무선 디버깅 기능으로 Acrux 가 이 폰에 직접 연결해요 [ 안드로이드 11 이상, 와이파이 필요 ]")
    + '<p id="adb-state" class="readout" role="status"></p>'
    + ["1. 설정 → 휴대전화 정보 → 소프트웨어 정보 → '빌드 번호' 7번 눌러서 개발자 옵션 켜기",
      "2. 아래 [페어링 시작] → 개발자 옵션 → 무선 디버깅 켜기 → '페어링 코드로 기기 페어링'",
      "3. 코드 창을 띄운 채로 화면 위를 내려서 Acrux 알림의 [코드 입력] 에 6자리 코드",
      "4. 한 번 페어링하면 다음부터는 무선 디버깅만 켜져 있으면 [연결] (재부팅 · 와이파이가 바뀌면 다시 켜기)"].map(step => text(step, 13, "fg")).join("")
    + `<div class="buttons">${button("페어링 시작", "biome:pair", "accent")}${button("연결", "biome:connect")}${button("개발자 옵션", "biome:developer")}</div>`)
  + card("biome-macro", "바이옴 알림", text("디스코드 웹후크 (여러 개면 줄바꿈)", 13, "fg")
    + `<textarea data-biome="webhooks" rows="2" spellcheck="false" aria-label="${tr("디스코드 웹후크")}" placeholder="https://discord.com/api/webhooks/…">${escape(cfg.webhooks.join("\n"))}</textarea>`
    + text("비공개 서버 링크", 13, "fg")
    + `<input class="wide" data-biome="psLink" type="url" aria-label="${tr("비공개 서버 링크")}" placeholder="https://www.roblox.com/share?code=…" value="${escape(cfg.psLink)}">`
    + text("시작할 때 이 서버에 입장하고 알림에 링크를 표시합니다. 비워 두면 현재 서버를 감시합니다.", 12)
    + toggle("레어 바이옴 @everyone [ GLITCHED, DREAMSPACE, CYBERSPACE ]", 'data-biome="everyone"', cfg.everyone)
    + toggle("안전 모드", 'data-biome="safeMode"', cfg.safeMode)
    + text("서버 ID 가 1분 이상 그대로일 때만 바이옴 알림을 보내요 · 다른 사람 서버에 잠깐 들어갔을 때 알림이 안 가게 · 미니 UI 의 안내를 누르면 타이머 건너뛰기", 12)
    + `<div class="buttons">${button("웹후크 테스트", "webhook-test")}</div>`)
  + card("biome-log-test", "바이옴 로그 테스트", text("모바일 로블록스가 바이옴 정보를 로그에 남기는지 확인해요.")
    + text("무선 디버깅을 연결한 뒤 [테스트 시작] → 로블록스로 Sol's RNG 에 들어가서 90초 동안 두기 (바이옴이 바뀌는 때면 더 좋아요). 결과는 기록 칸에 떠요.", 13, "fg")
    + `<div class="buttons">${button("테스트 시작 (90초)", "biome:testLogs", "accent", "biome-test-button")}</div>`
    + text("결과 (기록 칸에도 같이 떠요 · 끝나면 알림)", 12)
    + '<pre id="biome-test-output"></pre>');
}

const renderers = { home, move: movementPage, bot: botPage, items:itemPage, fish: fishing, biome: biomePage, log: logs, settings };
const destinations: Record<Page, [string, string, string?][]> = {
  home: [
    ["setup", "자동 낚시 준비", "시작 방법 tutorial setup はじめ方"],
    ["ready", "필수 권한", "접근성 화면 캡처 권한 accessibility capture 画面 録画"],
    ["state", "상태", "보정 초기화 reset リセット"], ["how", "사용법", "도움말 안내 help guide 使い方"], ["donate", "후원"],
  ],
  fish: [
    ["fishing-test", "낚시 테스트", "물고기 테스트 fish"], ["statistics", "낚시 통계", "성공률 stats"],
    ["fishing-options", "세부 설정", "입질 대기 터치 지연 릴링 reel"],
    ["movement", "이동 · 판매"], ["sell", "판매", "판매 클릭 sell"],
  ],
  move: [
    ["movement-goal", "길 기록", "길찾기 경로 목적지 지정 이동 기록 route path record 経路記録"],
    ["movement-info", "스폰에서 출발", "조이스틱 점프 joystick spawn"], ["spawn", "스폰과 이동 거리", "리셋 대기 거리 보정 속도"],
    ["share-routes", "길 공유", "복사 붙여넣기 copy paste 経路"],
    ["places", "저장된 위치 · 길", "저장 좌표 길 지우기 초기화"],
    ["route-history", "지름길과 이동 기록", "이동 기록 공유 결과 공유 타일 후보 화면 보정 동의 history share route data tiles shortcuts 移動記録の共有"],
  ],
  settings: [
    ["overlay-settings", "조작 창", "UI 오버레이 미니 창 투명도 위치 초기화 접기 overlay opacity オーバーレイ"],
    ["language", "언어", "한국어 English 日本語 language 言語"], ["update", "업데이트", "버전 빌드 version"],
    ["quiet", "매크로 중 알림 끄기", "방해 금지 접근 권한 do not disturb サイレント"],
    ["discord-link", "디스코드 연결", "디코 discord 로그인"], ["bug-report", "버그 보고", "자동 신고 클립 영상 오류 자동 리포트 report clip"],
    ["debug-settings", "디버깅 모드"], ["info", "정보"],
  ],
  biome: [
    ["biome-status", "바이옴 매크로"], ["biome-macro", "바이옴 알림", "웹훅 웹후크 디스코드 멘션 브섭 비공개 서버 webhook discord"],
    ["wireless", "무선 디버깅 연결", "ADB 페어링"], ["biome-log-test", "바이옴 로그 테스트"],
  ],
  log: [["recent", "로그", "기록 오류 에러 error log ログ"]],
  items: [["item-state", "아이템 사용"], ["item-list", "아이템 추가"], ["item-options", "설정"], ["item-pos", "위치", "인벤토리 inventory"]],
  bot: [["server-check", "서버 체크", "봇 명령어 서버 확인 server"]],
};

let pendingJump = "";
function focusCard(id: string) {
  const target = document.getElementById(id);
  if (!target) { pendingJump = id; return; } // Item settings can arrive after the tab opens.
  pendingJump = "";
  const scroll = element("scroll");
  positionPage(scroll, Math.max(0, target.offsetTop - 4));
  target.tabIndex = -1;
  target.focus({ preventScroll: true });
  target.classList.remove("found");
  void target.offsetWidth;
  target.classList.add("found");
}

function go(id: string) {
  const entry = tabs.find(([tab]) => destinations[tab].some(([key]) => key === id));
  if (!entry) return;
  select(entry[0]);
  focusCard(id);
}

function findFeature() {
  const entries: Destination[] = (Object.keys(guideNames) as GuideId[]).slice(1).map(id => ({
    title: t(guideNames[id]), group: t("사용법"), keywords: guideNames[id] + " 자동 보정 guide",
    open: () => startGuide(id),
  }));
  for (const [tab, name] of tabs) {
    for (const [id, label, keys = ""] of destinations[tab]) {
      entries.push({ title: t(label), group: t(name), keywords: name + " " + label + " " + keys, open: () => go(id) });
    }
  }
  openFinder(entries);
}

function renderPage() {
  const main = element("pages");
  const selectedCard = main.querySelector<HTMLElement>(".found:focus")?.id;
  const previous = main.querySelector(".cards")?.getAttribute("data-page") === page
    ? element("scroll").scrollTop : pageMemory.get(page);
  main.innerHTML = '<nav id="jumps"></nav><div id="scroll"><div class="cards" data-page="' + page + '">' + renderers[page]() + "</div></div>";
  const scroll = element("scroll");
  const jump = element("jumps");
  const sections = [...main.querySelectorAll<HTMLElement>(".card, acrux-route-learning")];
  jump.hidden = page === "home" || sections.length < 3;
  if (!jump.hidden) {
    jump.innerHTML = sections.map(card =>
      `<button class="chip" data-action="jump:${card.id}">${card.dataset.title ?? tr("지름길과 이동 기록")}</button>`).join("");
  }
  applyStatus();
  const destination = pendingJump || selectedCard;
  if (destination) focusCard(destination);
  else positionPage(scroll, previous ?? 0);
  if (jump.hidden) return;
  const mark = () => {
    const at = scroll.scrollTop > 0 && scroll.scrollHeight - scroll.scrollTop <= scroll.clientHeight + 1
      ? sections.length - 1 : sections.findLastIndex(section => section.offsetTop <= scroll.scrollTop + 40);
    const active = jump.children[Math.max(0, at)];
    if (active.getAttribute("aria-pressed") === "true") return;
    [...jump.children].forEach(child => child.setAttribute("aria-pressed", String(child === active)));
    active.scrollIntoView({ block: "nearest", inline: "nearest" });
  };
  scroll.addEventListener("scroll", mark, { passive: true });
  mark();
}

function renderChrome() {
  const title = tabs.find(([id]) => id === page)![1];
  const search = `<button class="find-open" type="button" data-action="find" aria-haspopup="dialog" aria-label="${tr("기능 찾기")}"><span>${tr("기능 찾기")}</span></button>`;
  element("header").innerHTML = `<button class="menu-open" type="button" data-action="drawer" aria-controls="drawer" aria-haspopup="dialog" aria-label="${tr("메뉴 열기")}">
      <svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20"><path d="M1 4h18M1 10h18M1 16h18" stroke="currentColor" stroke-width="2"/></svg>
    </button>
    <div><h1>${page === "home" ? "Acrux Mobile Alpha" : tr(title)}</h1>
      <div class="online">V${escape(displayVersion())} <span>●</span> Now Active <b id="online-count">--</b></div>
    </div>${search}`;
  if (drawer.open) return;
  drawer.setAttribute("aria-label", t("전체 메뉴"));
  const tabLink = ([id, name, hints]: Tab) =>
    `<button type="button" class="tab" data-action="tab:${id}" ${id === page ? 'aria-current="page"' : ""}>
      ${tr(name)}<small>${hints.map(tr).join(" · ")}</small>
    </button>`;
  drawer.innerHTML = `<div class="drawer-head"><h2>Acrux Mobile Alpha</h2>${button("닫기", "close")}</div>
    ${search}
    <nav id="tabs" aria-label="${tr("전체 메뉴")}">
      <div class="tab-list">${featureTabs.map(tabLink).join("")}</div>
      ${tabLink(settingsTab)}
    </nav>`;
}

function openDrawer() {
  drawer.showModal();
  drawer.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest" });
}

function render() {
  document.documentElement.lang = overlay.lang;
  renderChrome();
  renderPage();
  renderGuide();
}

function select(next: Page) {
  if (next === page) return;
  pendingJump = "";
  pageMemory.set(page, element("scroll").scrollTop);
  page = next;
  localStorage.setItem(tabKey, JSON.stringify(page));
  render();
}

function setText(id: string, value: string) {
  const target = document.getElementById(id);
  if (target && target.textContent !== value) target.textContent = value;
}

function statsText(prefix: string, s: Stats) {
  const total = s.success + s.junk + s.fail;
  [s.success, s.junk, s.fail, total ? ((s.success + s.junk) / total * 100).toFixed(1) + "%" : "-"]
    .forEach((value, i) => setText(`${prefix}-${i}`, String(value)));
}

function applyStatus() {
  applyDiscord();
  const s = current;
  const session = s?.stats ?? zero;
  const accessText = transport.access === "stable" ? "정식판만 켜짐 · Alpha를 확인하세요"
    : transport.access === "connecting" || transport.access === "connected" ? "Alpha 연결 대기 중"
    : transport.access === "unknown" ? "연결 상태 확인 필요" : "꺼짐";
  setText("access-state", t(s?.inputReady ? "✓ 켜짐" : accessText));
  setText("access-button", t(s?.inputReady ? "설정" : "켜기"));
  setText("capture-state", t(s?.captureReady ? "✓ 캡처 중" : "꺼짐"));
  setText("capture-button", t(s?.captureReady ? "캡처 중지" : "캡처 시작"));
  if (page === "home") {
    setText("quiet-state", t(transport.quiet ? "✓ 켜짐" : "꺼짐"));
    element("quiet-state").classList.toggle("ok", transport.quiet);
    for (const [name, done] of [["access", s?.inputReady], ["capture", s?.captureReady], ["quiet", transport.quiet]] as const) {
      element(name + "-button").classList.toggle("accent", !done);
    }
    element("reset-cal").hidden = !s?.calibrated && !s?.positions;
    element("ready").querySelector<HTMLElement>(".tip")!.hidden = !!s?.inputReady;
    syncSetup();
  }
  document.getElementById("access-state")?.classList.toggle("ok", !!s?.inputReady);
  document.getElementById("capture-state")?.classList.toggle("ok", !!s?.captureReady);
  setText("run-state", t(s?.message === "대기 중" || !s ? "대기" : s.message) + "\n"
    + t("성공 {0} · 쓰레기 {1} · 실패 {2}").replace("{0}", String(session.success)).replace("{1}", String(session.junk)).replace("{2}", String(session.fail))
    + "  (" + t("이번 실행") + ")");
  const positions = s?.positions;
  const measured = s?.reelMeasurement;
  setText("reel-measurement", measured ? t("터치 지연 {0}초").replace("{0}", measured[0].toFixed(2))
    + (measured[1] ? " · " + t("누르는 자리 {0}번").replace("{0}", String(measured[1] + 1)) : "") : t("아직 없음 — 첫 릴링 때 잼"));
  setText("cal-state", [[t("대기 창"), positions?.panel], [t("미니게임 창"), positions?.reel], [t("결과창"), positions?.result]]
    .map(([name, pos]) => name + ": " + t(pos ? "있음" : "없음")).join("  ·  ")
    + (s?.calibrated ? "" : "\n→ " + t("로블록스에서 ⚙ → [낚시] → 낚시 자동 보정을 해야 함")));
  statsText("run", session);
  statsText("total", s?.totals ?? zero);
  if (page === "fish" || page === "move") applyNavigation();
  if (page === "items") {
    setText("item-result", current?.featureStatuses?.mitem?.msg ?? "");
    const points=[["inventory_pos","Inventory"],["items_pos","Items"],["search_pos","Search"],["item_pos","아이템 칸"],["amount_pos","수량 입력칸"],["use_pos","Use"],["item_ocr_a","이름 읽는 칸 왼쪽 위"],["item_ocr_b","이름 읽는 칸 오른쪽 아래"]];
    setText("item-positions",points.map(([key,label])=>(nav.positions[key]?"✓ ":"· ")+t(label)).join("\n"));
  }
  if (page === "bot") setText("server-positions", serverButtons.map(([key,label]) => (nav.positions[key] ? "✓ " : "· ") + t(label)).join("\n"));
  setText("online-count", online.online === null ? "--" : String(online.online));
  const wireless = document.getElementById("adb-state");
  if (wireless && wireless.dataset.connection !== transport.connection) {
    wireless.dataset.connection = transport.connection;
  }
  setText("adb-state", t(transport.connection === "ok" ? "✓ 무선 디버깅 연결됨" : transport.connection === "pair" ? "무선 디버깅 페어링 필요" : "무선 디버깅 연결 안 됨"));
  setText("biome-state", t("지금 바이옴: {0} · {1}").replace("{0}", biome.current ?? "-").replace("{1}", t(biome.message)));
  setText("biome-test-output", transport.testOutput || t("아직 기록 없음"));
  setText("biome-test-button", t(transport.testUntil > Date.now() ? "테스트 중…" : "테스트 시작 (90초)"));
  const testButton = document.getElementById("biome-test-button") as HTMLButtonElement | null;
  if (testButton) testButton.disabled = transport.testUntil > Date.now();
  syncBiomeControls();
  for (const field of document.querySelectorAll<HTMLInputElement>("input[data-biome]")) {
    if (field.type === "checkbox") field.checked = !!biome.settings[field.dataset.biome as "everyone" | "safeMode"];
  }
  if (page === "log") void invoke<string[]>("fishing_log").then(lines =>
    setText("records", lines.length ? lines.map(t).join("\n") : t("아직 기록 없음"))).catch(() => {});
}

async function setup(action: Setup, options?: (Overlay & { reset?: boolean }) | { action: string } | { guideId: string; index: number; steps: string }) {
  return invoke<void>("android_setup", { action, options });
}

async function syncOverlay(reset = false) {
  if (current?.platform === "android") await setup("overlay", { ...overlay, reset });
  localStorage.setItem(prefsKey, JSON.stringify(overlay));
}

async function refresh() {
  if (document.hidden || busy || biomeWrite) return;
  const ticket = ++request;
  try {
    const next = await status();
    if (ticket !== request || document.hidden) return;
    const nextDiscord = document.getElementById("discord-status") ? await discordState() : undefined;
    const nextBiome = await biomeStatus();
    const nextTransport = await invoke<typeof transport>("biome_transport");
    const nextOnline = await invoke<typeof online>("online_status");
    const nextReports = next.platform === "android" && (page === "settings" || page === "log") ? await reportAction("get") : undefined;
    const nextItems = page === "items" && !itemSettings ? await invoke<ItemSettings>("mobile_item_settings") : undefined;
    const nextNavigation = page === "home" || page === "fish" || page === "move" || page === "bot" || page === "items" || guide?.id === "move" || guide?.id === "sell"
      ? await invoke<NavigationState>("navigation_status") : undefined;
    if (ticket !== request || document.hidden) return;
    if (element("problem").dataset.source === "refresh") element("problem").hidden = true;
    if (nextDiscord) discord = nextDiscord;
    online = nextOnline;
    biome = nextBiome;
    transport = nextTransport;
    const initial = !current;
    current = next;
    if (nextNavigation) nav = nextNavigation;
    if(nextReports){
      const redraw=!reports || reports.quiet!==nextReports.quiet || !!reports.crash!==!!nextReports.crash;
      reports=nextReports;
      if(redraw) renderPage();
      setText("update-result", t(reports.updateStatus));
      setText("report-result", t(({ok:"버그 보고를 보냈습니다.",net:"전송 대기 중",rate:"잠시 뒤 다시 전송합니다.",bad:"보고를 보낼 수 없습니다."} as Record<string,string>)[reports.result] || ""));
    }
    if(nextItems) { itemSettings=nextItems; renderPage(); }
    if (initial) {
      render();
      if (next.platform === "android") {
        void setup("biome", { action: "refresh" }).catch(error => showProblem(error));
        void syncOverlay().catch(error => showProblem(error));
      }
    } else {
      applyStatus();
      guideStatus();
    }
  } catch (error) {
    if (ticket === request) showProblem(error, "refresh");
  }
}

interface Step {
  title: string;
  body: string;
  check?: "inputReady" | "captureReady" | "quiet" | "calibrated" | "movement";
  action?: "accessibility" | "capture" | "report:quiet";
  optional?: boolean;
  position?: string;
  route?: "fish" | "sell";
}

const guideSteps: Record<GuideId, Step[]> = {
  ready: [
    { title: "시작 준비", body: "접근성, 화면 캡처, 방해 금지 접근을 차례로 확인합니다. 이미 켜진 권한은 다시 설정할 필요가 없습니다." },
    { title: "접근성 권한 켜기", body: "게임 화면을 터치하려면 접근성 서비스가 필요합니다.\n\n설정 → 접근성 → 설치된 앱에서 Acrux Mobile Alpha를 선택하세요. 정식판과 알파는 각각 설정합니다.\n\n권한을 허용한 뒤 앱으로 돌아와 연결 상태를 확인하세요.", check: "inputReady", action: "accessibility" },
    { title: "화면 캡처 시작", body: "매크로가 화면을 보고 낚시 상태와 버튼을 찾는 데 필요합니다. 오류 보고를 켜면 설정에 따라 Roblox 창의 최근 화면이 보고에 포함됩니다.\n\n공유 창이 뜨면 '전체 화면' 을 선택해 주세요.", check: "captureReady", action: "capture" },
    { title: "③ 방해 금지 접근", body: "매크로를 시작할 때 방해 금지를 켜고 종료하면 원래 상태로 되돌립니다.", check: "quiet", action: "report:quiet" },
    { title: "로블록스 준비", body: "· 로블록스 (Sol's RNG) 를 가로 전체 화면으로 실행합니다.\n· 로블록스 설정 → 이동 방식을 '조이스틱' (클래식) 으로 바꿉니다.\n\n로블록스 위에는 작은 Acrux 창이 표시되며, 끌어서 옮길 수 있습니다. 이 안내도 그 옆에 이어서 표시됩니다." },
    { title: "준비 완료", body: "이제 로블록스를 열어 주세요. 다음 안내 (낚시 보정) 가 이어서 표시됩니다." },
  ],
  fish: [
    { title: "낚시 보정", body: "낚시 창 · 미니게임 창 · 결과창의 위치를 이 기기 화면에 맞춥니다. 처음 한 번만 하면 됩니다." },
    { title: "낚시 자리로 이동", body: "로블록스에서 낚시 자리로 이동해 Fish 버튼이 보이게 해 주세요.\n\nAcrux 창이 낚시 창을 가린다면 위쪽 구석으로 옮겨 주세요." },
    { title: "낚시 자동 보정", body: "Acrux 창 ⚙ → [낚시] → 강조된 '낚시 자동 보정' 을 누르고 끝날 때까지 기다려 주세요. Fish 를 한 번 던져 창 위치를 자동으로 맞춥니다.\n\n보정하는 동안에는 이 안내가 잠시 숨겨집니다.", check: "calibrated" },
    { title: "낚시 보정 완료", body: "자동 낚시를 시작하려면 이동과 판매 설정도 필요합니다. 홈에서 남은 단계를 확인하세요." },
  ],
  move: [
    { title: "이동 설정", body: "스폰을 원점으로 방향 전환과 점프를 기록합니다. 화면은 이동 시간을 보정하는 데만 쓰며, 길이 막혀 보여도 계속 이동합니다.\n\n조이스틱 → 스폰 재설정 버튼 → 낚시 장소 길 순서로 설정합니다." },
    { title: "조이스틱 찾기", body: "Acrux 창 ⚙ → [조이스틱] → 강조된 '조이스틱 찾기' 를 눌러 주세요.\n\n로블록스 이동 방식이 '조이스틱' 이어야 합니다. 자동으로 찾지 못하면 '조이스틱 직접 지정' 을 사용할 수 있습니다.", check: "movement", position: "stick_edge" },
    { title: "점프 버튼 위치", body: "길 기록에서 점프를 쓰려면 설정해 주세요. 위치를 정할 때는 십자 포인터가 표시되며, 화면을 끌면 그만큼 움직이고 [확인] 으로 저장됩니다.\n\n점프를 쓰지 않는다면 건너뛰어도 됩니다.", check: "movement", position: "jump_btn", optional: true },
    ...savedPlaces.slice(1, 4).map(([position, name]) => ({
      title: "'" + name + "' 위치",
      position,
      body: "⚙ → [스폰] → 강조된 항목을 누르고, 십자 포인터를 해당 버튼 위에 맞춘 뒤 [확인] 을 눌러 주세요.\n\n메뉴 · 재설정 화면을 직접 열어 둔 상태에서 맞추면 더 정확합니다.",
      check: "movement" as const,
    })),
    { title: "낚시 장소 길 기록", body: "⚙ → [길] → 낚시 장소 '길 기록' 을 눌러 주세요.\n\n스폰 재설정 후 패드가 나타나면 직접 걸어가세요. 기록 중에 카메라를 돌리지 마세요.\n· W A S D 탭 = 켜기 · 다시 탭 = 끄기 · 모서리 = 대각선 · ■ = 멈춤\n· 점프 탭 = 한 번 · [홀드] = 계속 누름\n\n■로 멈춘 뒤 [도착]으로 저장하세요. [정지]는 기록을 취소합니다.", check: "movement", route: "fish" },
    { title: "이동 설정 완료", body: "⚙ → [길]에서 낚시 장소까지의 길을 확인하세요. 자동 낚시를 시작하기 전에 판매 설정도 마쳐야 합니다." },
  ],
  sell: [
    { title: "판매 설정", body: "인벤토리가 가득 차면 판매 장소로 이동해 물고기를 판매한 뒤 돌아옵니다.\n\n판매 장소 길 → 대화 버튼 → 판매 자동 보정 순서로 설정합니다. [ 이동 설정이 먼저 필요합니다 ]" },
    { title: "판매 장소 길 기록", body: "⚙ → [길] → 물고기 판매 장소 '길 기록' 을 누른 뒤, 스폰에서 Captain Flarg 앞까지 WASD 패드로 이동하고 [도착] 을 눌러 주세요.", check: "movement", route: "sell" },
    { title: "대화 버튼 위치", body: "판매 장소에 선 상태로 ⚙ → [판매] → 강조된 '대화 버튼' 을 누르고, 포인터를 화면의 대화 버튼에 맞춘 뒤 [확인] 을 눌러 주세요.", check: "movement", position: "talk_btn" },
    { title: "판매 자동 보정", body: "⚙ → [판매] → '판매 자동 보정' 을 누른 뒤, Captain Flarg 앞에서 대화 버튼을 직접 눌러 주세요. 대화창 · 상점 · 확인창의 위치를 자동으로 찾습니다.\n\n확인창 위치까지 찾으려면 물고기를 가진 상태에서 진행해 주세요.", check: "movement" },
    { title: "판매 테스트", body: "⚙ → [판매] → '판매 한 번 해 보기' 로 판매가 끝까지 되는지 확인할 수 있습니다. 건너뛰어도 됩니다.", optional: true },
    { title: "판매 설정 완료", body: "[시작] 을 누르면 낚시 중 인벤토리가 가득 찼을 때 판매하고 돌아옵니다." },
  ],
};
let guide: { id: GuideId; index: number; wasReady: boolean } | null = null;

function ready(step: Step) {
  if (step.check === "quiet") return transport.quiet;
  if (step.position === "stick_edge") return !!nav.positions.stick_center && !!nav.positions.stick_edge;
  if (step.position) return !!nav.positions[step.position];
  if (step.route) return nav[step.route] > 0;
  if (step.check === "movement") return savedPlaces.slice(6).every(([key]) => nav.positions[key]);
  return !step.check || !!current?.[step.check];
}

function incompleteStep(id: GuideId) {
  return guideSteps[id].findIndex(step => !step.optional && !ready(step));
}

function syncSetup() {
  const panel = element("setup-next");
  if (!current) { setText("setup-next", t("불러오는 중…")); return; }
  let next: GuideId | undefined;
  const running = current.macroRunning || current.phase !== "idle";
  for (const [i, id] of (Object.keys(guideNames) as GuideId[]).entries()) {
    const done = incompleteStep(id) < 0;
    if (!done && !next) next = id;
    const item = element("step-" + id);
    const number = item.querySelector("span")!;
    const marker = done ? "✓" : String(i + 1);
    if (number.textContent !== marker) number.textContent = marker;
    item.classList.toggle("complete", done);
    item.classList.toggle("next", next === id && overlay.visible && !running);
  }
  const pending = next && guideSteps[next][incompleteStep(next)];
  const status = !overlay.visible ? "조작 창이 꺼져 있습니다." :
    running ? current.message || "실행 중" :
    pending ? pending.title : "Roblox에서 Acrux 조작 창의 시작을 누르세요.";
  const action = !overlay.visible ? button("조작 창 켜기", "toggle-ui", "accent") :
    running ? button("상태", "go:state") :
    next ? button(next === "ready" && !current.inputReady ? "설정 시작" : "이어 하기", "resume:" + next, "accent") : "";
  const content = `<strong>${tr(status)}</strong>${action}`;
  if (panel.dataset.content !== content) {
    panel.dataset.content = content;
    panel.innerHTML = content;
  }
}

function startGuide(id: GuideId, index = 0) {
  guide = { id, index, wasReady: ready(guideSteps[id][index]) };
  renderGuide();
}

function resumeGuide(id: GuideId) {
  // The fishing position is not detectable until Fish is visible.
  const first = incompleteStep(id);
  startGuide(id, id === "fish" && first > 0 ? first - 1 : Math.max(0, first));
}

function routeGuide(route: "fish" | "sell") {
  const id = route === "fish" ? "move" : "sell";
  const missing = guideSteps.move.findIndex(step => step.position && !step.optional && !ready(step));
  if (missing >= 0) startGuide("move", missing);
  else startGuide(id, guideSteps[id].findIndex(step => step.route === route));
}

function closeGuide() {
  guide = null;
  renderGuide();
}

let lastGuidePayload = "";
function syncGameGuide() {
  if (current?.platform !== "android") return;
  const id = guide?.id ?? "";
  const index = guide?.index ?? -1;
  const state = [id, index, overlay.lang].join("/");
  if (state === lastGuidePayload) return;
  lastGuidePayload = state;
  const steps = guide ? guideSteps[guide.id].map(step => ({ ...step, title:t(step.title), body:t(step.body) })) : [];
  void setup("guide", { guideId:id, index, steps:JSON.stringify(steps) }).catch(() => { lastGuidePayload = ""; });
}
window.addEventListener("acrux-guide-index", event => {
  const update = (event as CustomEvent<{id:string;index:number}>).detail;
  if (!guide || update?.id !== guide.id || !Number.isInteger(update.index)) return;
  if (update.index < 0) { closeGuide(); return; }
  const steps = guideSteps[guide.id];
  if (update.index >= steps.length) {
    const previous = guide.id;
    closeGuide();
    if (previous === "ready" && !current?.calibrated) startGuide("fish");
    return;
  }
  guide.index = update.index;
  guide.wasReady = ready(steps[guide.index]);
  renderGuide();
});

function renderGuide() {
  syncGameGuide();
  const dialog = element<HTMLDialogElement>("guide");
  if (!guide) {
    if (dialog.open) dialog.close();
    return;
  }
  const steps = guideSteps[guide.id];
  const step = steps[guide.index];
  dialog.innerHTML = `<div class="guide-label"><b>${tr(guideNames[guide.id])}</b><span>${guide.index + 1} / ${steps.length}</span>${button("닫기", "guide-close")}</div>
    <h2 id="guide-title" tabindex="-1">${tr(step.title)}</h2><p class="guide-body readout">${tr(step.body)}</p>
    <p id="guide-error" class="warning" role="alert"></p>
    ${step.action ? `<div class="buttons guide-action">${button(step.action === "capture" ? "시작" : "설정", step.action, "accent")}<strong id="guide-action-state"></strong></div>` : ""}
    ${step.check === "movement" || step.check === "calibrated" ? text("Roblox 화면의 Acrux 조작 창에서 설정하세요.", 12, "warning") : ""}
    <div class="guide-controls">
      ${guide.index === 0 ? "" : button("이전", "guide-prev")}
      ${step.optional ? button("이 단계 건너뛰기", "guide-skip") : ""}
      ${button(guide.index === steps.length - 1 ? "완료" : "다음", "guide-next", "accent", "guide-next")}
    </div>`;
  element<HTMLButtonElement>("guide-next").disabled = !ready(step);
  showGuideAction(step);
  if (!dialog.open) dialog.showModal();
  dialog.scrollTop = 0;
  element("guide-title").focus({ preventScroll: true });
}

function moveGuide(direction: number, skip = false) {
  if (!guide) return;
  const steps = guideSteps[guide.id];
  const step = steps[guide.index];
  if (direction > 0 && !ready(step) && !(step.optional && skip)) return;
  const next = guide.index + direction;
  if (next < 0) return;
  if (next === steps.length) {
    const id = guide.id;
    closeGuide();
    if (id === "ready" && !current?.calibrated) startGuide("fish");
    return;
  }
  guide.index = next;
  guide.wasReady = ready(steps[next]);
  renderGuide();
}

function guideStatus() {
  if (!guide) return;
  const step = guideSteps[guide.id][guide.index];
  const ok = ready(step);
  element<HTMLButtonElement>("guide-next").disabled = !ok;
  showGuideAction(step);
  if (ok && !guide.wasReady) moveGuide(1);
  else guide.wasReady = ok;
}

function showGuideAction(step: Step) {
  if (!step.action) return;
  element("guide-action-state").parentElement!.hidden = ready(step);
  setText("guide-action-state", t(ready(step) ? "✓ 켜짐" : "아직 꺼짐"));
  document.getElementById("guide-action-state")?.classList.toggle("ok", ready(step));
}

function syncBiomeControls() {
  const start = document.querySelector<HTMLButtonElement>("#biome-start");
  const stop = document.querySelector<HTMLButtonElement>("#biome-stop");
  if (start) start.disabled = busy || biome.settings.enabled;
  if (stop) stop.disabled = busy || !biome.settings.enabled;
}

async function perform(action: string) {
  const [name, arg] = action.split(":");
  if (name === "drawer") return openDrawer();
  if (drawer.open) drawer.close();
  if (name === "close") return;
  if (name === "find") return findFeature();
  if (name === "dismiss") { element("problem").hidden = true; return; }
  if (name === "retry") return refresh();
  if (name === "go") return go(arg);
  if (name === "resume") return resumeGuide(arg as GuideId);
  if (name === "record") return routeGuide(arg as "fish" | "sell");
  if (name === "tab") return select(arg as Page);
  if (name === "jump") return focusCard(arg);
  if (name === "guide") return startGuide(arg as GuideId);
  if (name === "guide-next") return moveGuide(1);
  if (name === "guide-prev") return moveGuide(-1);
  if (name === "guide-skip") return moveGuide(1, true);
  if (name === "guide-close") return closeGuide();

  if (name === "biome" && biomeWrite) {
    const saved = await biomeWrite;
    if (!saved && arg === "start") return;
  }
  if (busy) return;
  busy = true;
  ++request;
  if (name === "biome") syncBiomeControls();
  const previous = { ...overlay };
  try {
    if (name === "lang" || name === "toggle-ui" || name === "reset-overlay") {
      if (name === "lang") overlay.lang = arg as Language;
      if (name === "toggle-ui") overlay.visible = !overlay.visible;
      await syncOverlay(name === "reset-overlay");
      if (!overlay.visible && current?.phase !== "idle") current = await control("stop");
      render();
      if (name === "reset-overlay") message("조작 창 위치를 왼쪽 위로 되돌림");
    } else if (name === "fish-test") {
      current = await control("testFish");
      applyStatus();
    } else if (name === "discord") {
      if (discord.linked) await unlinkDiscord();
      else if (discord.code) await cancelDiscord();
      else await linkDiscord();
      discord = await discordState();
      applyDiscord();
    } else if (name === "biome") {
      if (arg === "start" || arg === "stop") {
        biome = await saveBiome("enabled", arg === "start");
      } else {
        await setup("biome", { action: arg });
      }
    } else if (name === "webhook-test") {
      await invoke("biome_test");
      message("테스트 전송 대기열에 추가됨");
    } else if (name === "clear-navigation") {
      await invoke("clear_navigation");
      nav = await invoke<NavigationState>("navigation_status");
      applyNavigation();
    } else if (name === "reset") {
      current = await invoke<Status>("reset", { kind: arg as Reset });
      applyStatus();
    } else if(name==="item-add" || name==="item-remove") {
      await changeItems(cfg=>{
        if(name==="item-add") cfg.items.push({id:crypto.randomUUID(),name:"",on:true,amount:1,trigger:"every",min:10,only:[],not:[],biomes:[]});
        else cfg.items.splice(Number(arg),1);
      });
    } else if(name==="report"){
      reports = await reportAction(arg);
      if (arg === "quiet") transport.quiet = reports.quiet;
      if (page === "settings" || page === "log") renderPage();
      else applyStatus();
      if(arg==="send")message("버그 신고를 전송 대기열에 추가했습니다.");
    } else if(name==="route") {
      if(arg==="copy"){
        const data=await invoke<{text:string}>("mobile_routes",{action:"copy"});
        await invoke("mobile_clipboard",{action:"copy",text:data.text});
        message("길을 복사했습니다.");
      }else{
        const value=arg==="paste"?await invoke<string>("mobile_clipboard",{action:"paste"}):undefined;
        await invoke("mobile_routes",{action:arg,text:value});message("길 설정을 저장했습니다.");
      }
    } else if(name==="item-run") {
      await invoke("mobile_item_action",{action:arg});
    } else if (name === "mobile-update") {
      await setup("updateApp", {action:"check"});
    } else if (name === "capture") {
      await setup(current?.captureReady && !guide ? "stopCapture" : "capture");
    } else {
      await setup(name as Setup);
    }
  } catch (error) {
    overlay = previous;
    showProblem(error, action);
  } finally {
    busy = false;
    syncBiomeControls();
    void refresh();
  }
}

document.addEventListener("click", event => {
  const target = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-action]");
  if (target?.dataset.action && !target.disabled) {
    const problem = element("problem");
    if (problem.contains(target) || target.dataset.action === problem.dataset.source) problem.hidden = true;
    void perform(target.dataset.action);
  }
});
element<HTMLDialogElement>("guide").addEventListener("cancel", event => {
  event.preventDefault();
  closeGuide();
});

const mobileWindow = window as Window & { acruxMobileBack?: () => boolean };
mobileWindow.acruxMobileBack = () => {
  const decline = document.querySelector<HTMLButtonElement>("#route-consent[open] [data-decline]");
  if (decline) { decline.click(); return true; }
  const finder = document.querySelector<HTMLDialogElement>("#feature-finder");
  if (finder) { finder.close(); finder.remove(); }
  else if (guide) closeGuide();
  else if (drawer.open) drawer.close();
  else if (page !== "home") select("home");
  else return false;
  return true;
};

document.addEventListener("change", async event => {
  const input = event.target as HTMLInputElement;
  const key = input.dataset.tuning as keyof Tuning | undefined;
  const movement = input.dataset.navigation as keyof NavigationOptions | undefined;
  if (busy) return;
  const id = input.closest(".card")?.id;
  const source = id ? "edit:" + id : "";
  const problem = element("problem");
  if (source && problem.dataset.source === source) problem.hidden = true;
  if (input.type === "number" && (movement || key || input.dataset.rule || input.dataset.itemOption)
      && (!Number.isFinite(input.valueAsNumber) || !input.validity.valid)) {
    const previous = movement ? nav.options[movement] : key ? current?.tuning[key] : input.defaultValue;
    input.value = String(previous ?? input.defaultValue);
    const label = input.getAttribute("aria-label") || input.closest(".row")?.querySelector("strong")?.textContent;
    const range = t("{0}~{1} 범위에서 {2} 단위로 입력하세요. 이전 값을 유지했습니다.")
      .replace("{0}", input.min).replace("{1}", input.max).replace("{2}", input.step || "1");
    showProblem(label ? label + " · " + range : range, source);
    return;
  }
  if (input.id === "auto-update") {
    busy = true;
    try {
      await setup("updateApp", {action:input.checked ? "autoOn" : "autoOff"});
      if (reports) reports.autoUpdate = input.checked;
    } catch (error) { input.checked = !input.checked; showProblem(error, source); }
    finally { busy = false; void refresh(); }
    return;
  }
  if(input.dataset.report && reports){
    busy=true;++request;
    try{
      const cfg={enabled:reports.enabled,clip:reports.clip,fps:reports.fps,quality:reports.quality,wifiOnly:reports.wifiOnly};
      const field=input.dataset.report;
      if(field==="enabled" || field==="clip" || field==="wifiOnly") cfg[field]=input.checked;
      else if(field==="fps" || field==="quality") cfg[field]=Number(input.value);
      reports=await reportAction("set",cfg);
    }catch(error){showProblem(error, source);}finally{busy=false;renderPage();void refresh();}
    return;
  }
  if (input.dataset.itemOption || input.dataset.rule !== undefined) {
    busy=true; ++request;
    try { await changeItems(cfg=>{
      const option=input.dataset.itemOption;
      if(option==="enabled" || option==="closeInventory") cfg[option]=input.checked;
      else if(option==="matchThreshold") cfg.matchThreshold=input.valueAsNumber;
      else {
        const rule=cfg.items[Number(input.dataset.rule)], field=input.dataset.field;
        if(!rule) return;
        if(field==="on") rule.on=input.checked;
        if(field==="name" || field==="trigger") rule[field]=input.value;
        if(field==="min" || field==="amount") rule[field]=input.valueAsNumber;
        if(field==="only" || field==="not" || field==="biomes") rule[field]=input.value.split(",").map(v=>v.trim().toUpperCase()).filter(Boolean);
      }
    }); } catch(error) { showProblem(error, source);renderPage(); } finally{busy=false;void refresh();}
    return;
  }
  if (input.dataset.biome) {
    // A pasted link is committed on blur immediately before the Start click.
    const field = input.dataset.biome;
    const value = field === "webhooks" ? input.value.split(/[\s,]+/).filter(Boolean)
      : input.type === "checkbox" ? input.checked : input.value.trim();
    ++request;
    const write = (biomeWrite ?? Promise.resolve(true)).then(async () => {
      try {
        biome = await saveBiome(field, value);
        return true;
      } catch (error) { showProblem(error, source); return false; }
    });
    biomeWrite = write;
    await write;
    if (biomeWrite === write) {
      biomeWrite = undefined;
      void refresh();
    }
  } else if (movement) {
    busy = true;
    ++request;
    try {
      const value = input.type === "checkbox" ? input.checked : input.valueAsNumber;
      const options = { ...nav.options, [movement]: value };
      await invoke("save_navigation", { options });
      nav = { ...nav, options };
    } catch (error) {
      showProblem(error, source);
    } finally {
      busy = false;
      if (input.type === "checkbox") input.checked = !!nav.options[movement];
      else input.value = String(nav.options[movement]);
      void refresh();
    }
  } else if (key && current) {
    const value = input.type === "checkbox" ? input.checked : input.valueAsNumber;
    busy = true;
    ++request;
    try {
      current = await saveTuning({ ...current.tuning, [key]: value });
    } catch (error) {
      if (input.type === "checkbox") input.checked = !!current.tuning[key];
      else input.value = String(current.tuning[key]);
      showProblem(error, source);
    } finally {
      busy = false;
      void refresh();
    }
  } else if (input.id === "debug-mode") {
    const toggle = input.valueAsNumber === 0;
    input.value = "100";
    if (!toggle) return;
    overlay.debug = !overlay.debug;
    try { await syncOverlay(); } catch (error) {
      overlay.debug = !overlay.debug;
      showProblem(error, source);
    }
    renderPage();
  } else if (input.id === "opacity" || input.id === "hide-on-app") {
    const previous = { ...overlay };
    if (input.id === "opacity") overlay.alpha = input.valueAsNumber;
    else overlay.hideOnApp = input.checked;
    try { await syncOverlay(); } catch (error) {
      overlay = previous;
      if (input.id === "opacity") input.value = String(overlay.alpha);
      else input.checked = overlay.hideOnApp;
      showProblem(error, source);
    }
  }
});

onSwipe(element("pages"), "page", openDrawer);
onSwipe(drawer, "drawer", () => drawer.close());
onBackdrop(drawer, () => drawer.close());
onBackdrop(element("guide"), closeGuide);

// The Android services own the session. A hidden settings page needs no
// polling, and a slow native response must not start overlapping poll loops.
let pollTimer: number | undefined;
let visibilityEpoch = 0;
function syncVisibility() {
  window.clearTimeout(pollTimer);
  const epoch = ++visibilityEpoch;
  if (document.hidden) {
    ++request;
    return;
  }
  async function poll() {
    await refresh();
    if (!document.hidden && epoch === visibilityEpoch) pollTimer = window.setTimeout(poll, 500);
  }
  void poll();
}

render();
window.dispatchEvent(new Event("acrux-ready"));
document.addEventListener("visibilitychange", syncVisibility);
syncVisibility();
