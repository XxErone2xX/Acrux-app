import { invoke } from "@tauri-apps/api/core";
import "./route-consent.css";

// Also wake the native sender when the history panel isn't mounted.
window.addEventListener("online", () => {
  void invoke("route_learning", {action:"online"}).catch(() => {
    // The native timer still retries if the webview was suspended.
  });
});

type Outcome = "unknown" | "success" | "failure" | "cast" | "dialog" | "cancelled" | "interrupted";
type Tile = { from: [number,number]; to: [number,number]; height: 0 | 1 | 2 };
type Attempt = {
  id: number; goal: "fish" | "shop" | { place: number }; result: Outcome;
  legs: number; ms: number; samples: number; changes: number; delta: number;
  shortcut?: { backtracks: number; corners: number; savedMs: number } | null;
  tiles: Tile[];
  canPin: boolean; referenceId: number | null; autoReference?: boolean;
};
type History = {
  enabled: boolean; shortcuts: boolean; problem: boolean; sharing: boolean; pending: number;
  shareTiles: boolean; pendingTiles: number; runs: Attempt[];
};

function tr(ko: string, en: string, ja: string) {
  const lang = document.documentElement.lang;
  return lang.startsWith("ja") ? ja : lang.startsWith("en") ? en : ko;
}

// Both shells signal once their saved language is applied. The choice belongs
// to the native profile, not the lifetime of a window or the history panel.
window.addEventListener("acrux-ready", async () => {
  const needed = await invoke<boolean>("route_learning", {action:"needsConsent"}).catch(() => false);
  if (needed === true) askToShare();
}, {once:true});

function askToShare(onSaved?: () => void) {
  if (document.getElementById("route-consent")) return;
  const dialog = document.createElement("dialog");
  dialog.id = "route-consent";
  dialog.className = "deco";
  dialog.setAttribute("data-notr", "");
  dialog.setAttribute("aria-labelledby", "route-consent-title");
  dialog.setAttribute("aria-describedby", "route-consent-info route-consent-privacy");
  dialog.innerHTML = `
    <h2 id="route-consent-title" tabindex="-1" autofocus>${tr("이동 기록을 공유할까요?", "Share route data?", "移動記録を共有しますか？")}</h2>
    <p id="route-consent-info">${tr(
      "길찾기 개선을 위해 앞으로의 이동 결과와 통계, 게임 내 좌표와 높이, 운영체제와 앱 버전을 Acrux에 보냅니다.",
      "Help Acrux improve navigation by sharing future trip results and stats, in-game coordinates and heights, your operating system and app version.",
      "経路の改善のため、今後の移動結果と統計、ゲーム内の座標と高さ、OSとアプリのバージョンをAcruxに送ります。")}</p>
    <p id="route-consent-privacy">${tr(
      "화면과 계정 정보는 보내지 않습니다. 기록은 최대 90일간 보관합니다.",
      "No screenshots or account details are sent. Acrux keeps the data for up to 90 days.",
      "画面やアカウント情報は送りません。記録は最長90日間保存します。")}</p>
    <p role="alert" hidden></p>
    <div><button type="button" data-decline>${tr("공유 안 함","Don’t share","共有しない")}</button>
      <button type="button" data-accept>${tr("공유하기","Share","共有する")}</button></div>`;
  const no = dialog.querySelector<HTMLButtonElement>("[data-decline]")!;
  const yes = dialog.querySelector<HTMLButtonElement>("[data-accept]")!;
  async function decide(share: boolean) {
    if (yes.disabled) return;
    no.disabled = yes.disabled = true;
    try {
      await invoke("route_learning", {action:share ? "acceptSharing" : "declineSharing"});
    } catch {
      // A failed opt-in never starts collection. Declining must always let
      // the user continue, even on a read-only device.
      if (share) {
        const error = dialog.querySelector<HTMLElement>('[role="alert"]')!;
        error.textContent = tr("설정을 저장하지 못해 공유를 켜지 않았습니다.",
          "Couldn’t save your choice. Sharing is off.", "設定を保存できませんでした。共有はオフのままです。");
        error.hidden = false;
        no.disabled = yes.disabled = false;
        return;
      }
    }
    dialog.close();
    dialog.remove();
    onSaved?.();
  }
  yes.onclick = () => void decide(true);
  no.onclick = () => void decide(false);
  dialog.onkeydown = event => event.stopPropagation();
  dialog.oncancel = event => { event.preventDefault(); void decide(false); };
  // The desktop shell draws the same corner marks as the mobile dialog.
  (window as Window & {addDeco?: (el: HTMLElement) => void}).addDeco?.(dialog);
  document.body.append(dialog);
  dialog.showModal();
}

function outcome(result: Outcome) {
  switch (result) {
    case "cast": return tr("성공 · 투척 확인", "Success · cast verified", "成功 · 投げ込み確認");
    case "dialog": return tr("성공 · 상점 확인", "Success · shop verified", "成功 · 店を確認");
    case "success": return tr("성공", "Success", "成功");
    case "failure": return tr("실패", "Failure", "失敗");
    case "cancelled": return tr("취소", "Cancelled", "キャンセル");
    case "interrupted": return tr("입력 중단", "Input interrupted", "入力中断");
    case "unknown": return tr("미확인", "Unconfirmed", "未確認");
  }
}

function goal(run: Attempt) {
  return run.goal === "fish" ? tr("낚시터", "Fishing", "釣り場")
    : run.goal === "shop" ? tr("상점", "Shop", "店")
    : tr("장소", "Place", "場所") + " " + (run.goal.place + 1);
}

function terrain(tiles: Tile[]) {
  if (!tiles?.length) return "";
  const labels = [tr("평지","Flat","平地"), tr("점프 가능","Jumpable","ジャンプ可"), tr("점프 불가","Too high","ジャンプ不可")];
  return `<strong>${tr("타일 높이 후보","Tile candidates","タイルの高さ候補")} · ${tiles.length}</strong>
    <small>${tr("스폰 기준 마이너 타일입니다. 후보는 이동에 적용되지 않습니다.",
      "Minor tiles from spawn. Candidates do not change movement.",
      "スポーン基準の小タイルです。候補は移動に反映されません。")}</small>
    ${tiles.map(t => `<div>(${t.from.join(", ")}) → (${t.to.join(", ")}) · ${t.height} ${labels[t.height]}</div>`).join("")}`;
}

// One component for the Android movement page and the Tauri desktop settings.
// No route polling while the page is closed or the WebView is hidden.
class RouteLearning extends HTMLElement {
  private readonly panel = this.attachShadow({mode: "open"});
  private timer?: number;
  private chosen?: number;
  private updating = false;
  private confirming = false;
  private snapshot = "";

  constructor() {
    super();
    this.panel.addEventListener("click", event => {
      const target = event.target;
      if (!(target instanceof HTMLButtonElement) || this.updating) return;
      const action = target.dataset.op;
      if (!action) return;
      if (action === "askSharing") {
        askToShare(() => void this.refresh());
        return;
      }
      this.confirming = action === "ask";
      this.snapshot = "";
      void this.refresh(action === "ask" || action === "cancel" ? "status" : action,
        target.dataset.id ? Number(target.dataset.id) : undefined);
    });
    this.panel.addEventListener("change", event => {
      if (event.target instanceof HTMLSelectElement) {
        this.chosen = Number(event.target.value);
        void this.refresh();
      }
    });
  }

  connectedCallback() {
    void this.refresh();
    this.timer = window.setInterval(() => {
      if (!document.hidden && this.getClientRects().length && !this.panel.activeElement?.matches("select")) {
        void this.refresh();
      }
    }, 2200);
  }
  disconnectedCallback() { window.clearInterval(this.timer); }

  private async refresh(action = "status", id?: number) {
    if (this.updating) return;
    this.updating = true;
    try {
      const data = await invoke<History>("route_learning", { action, id });
      if (!this.isConnected) return;
      const key = JSON.stringify([data, this.chosen, document.documentElement.lang]);
      if (this.snapshot === key) return;
      this.snapshot = key;
      const selected = data.runs.find(r => r.id === this.chosen) ?? data.runs[0];
      const detailsOpen = selected && this.panel.querySelector<HTMLDetailsElement>(`details[data-id="${selected.id}"]`)?.open;
      const ok = data.runs.filter(r => ["cast","dialog","success"].includes(r.result)).length;
      const failed = data.runs.filter(r => r.result === "failure").length;
      const pending = data.runs.filter(r => r.result === "unknown").length;
      const sharing = data.sharing || data.shareTiles;
      const shareLabel = data.sharing === data.shareTiles ? tr("이동 기록 공유", "Share route data", "移動記録の共有")
        : data.sharing ? tr("이동 결과만 공유 중", "Sharing results only", "移動結果のみ共有中")
        : tr("구간 정보만 공유 중", "Sharing terrain only", "地形情報のみ共有中");
      const title = tr("지름길과 이동 기록", "Shortcuts & history", "近道と移動履歴");
      this.panel.innerHTML = `<style>
        :host{display:block;color:inherit;font:inherit;margin:12px 0 0;min-width:0}
        section{padding:14px;border:1px solid #8885;border-radius:12px;line-height:1.55}
        header,footer,.reply,.summary{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
        header,footer{justify-content:space-between}strong{font-size:15px}
        p,.summary,small{display:block;font-size:12px;opacity:.85;margin:7px 0}
        .summary{display:flex;gap:14px;font-variant-numeric:tabular-nums;opacity:1}
        button,select{font:inherit;font-size:13px;color:inherit;padding:7px 11px;
          border-radius:7px;border:1px solid #8886;background:#8881;cursor:pointer;min-height:34px}
        select{width:100%;max-width:100%;text-overflow:ellipsis}option{background:Canvas;color:CanvasText}
        button[aria-pressed="true"],[data-op=success]{background:#4552cd;color:white;border-color:transparent}
        button:hover{border-color:currentColor}footer{margin-top:10px}
        footer button{font-size:12px}button:focus-visible,select:focus-visible{outline:2px solid currentColor}
        aside{justify-content:space-between;margin-top:12px;padding-top:12px;border-top:1px solid #8884}
        aside strong{font-size:13px}button{max-width:100%;overflow-wrap:anywhere}
        details{font-size:12px;font-variant-numeric:tabular-nums;margin:8px 0}
        summary{cursor:pointer;font-weight:600}
        .warning{color:#ec9166}
      </style><section>
      <header><strong>${title}</strong>
        <button type="button" data-op="${data.shortcuts ? "shortcutsOff" : "shortcutsOn"}" aria-pressed="${data.shortcuts}">${data.shortcuts ? tr("지름길 시도 켜짐","Shortcuts on","近道オン") : tr("지름길 시도 꺼짐","Shortcuts off","近道オフ")}</button>
      </header>
      <p>${tr("되돌아간 거리를 줄이고 가까운 모퉁이는 대각선으로 걷습니다. 턱이나 벽에 걸리면 끄세요. 저장한 길은 그대로입니다.",
        "Skip retraced steps and cut nearby corners diagonally. Turn this off if a ledge or wall gets in the way. Your saved route stays intact.",
        "引き返した距離を省き、近くの角を斜めに進みます。段差や壁に引っかかる場合はオフにしてください。記録した経路は変わりません。")}</p>
      <div class="reply">
        <button type="button" data-op="${data.enabled ? "off" : "on"}" aria-pressed="${data.enabled}">${data.enabled ? tr("화면 보정 켜짐", "Correction on", "補正オン") : tr("화면 보정 꺼짐","Correction off","補正オフ")}</button>
      </div>
      <p>${tr("화면이 충분히 기록된 첫 성공을 기준으로 다음부터 걷는 시간을 조절합니다. 화면이 달라도 계속 이동합니다.",
        "The first successful trip with enough samples sets the timing reference. You keep moving even if the scene changes.",
        "画面の記録が十分な最初の成功を基準に、次回から歩行時間を調整します。画面が違っても移動します。")}</p>
      <div class="summary"><span>${outcome("success")} ${ok}</span><span>${outcome("failure")} ${failed}</span><span>${outcome("unknown")} ${pending}</span></div>
      ${selected ? `<select aria-label="${tr("이동 기록","Route history","移動履歴")}"></select>
      ${selected.result === "unknown" ? `<div class="reply">${tr("목적지에 도착했나요?", "Did you reach the destination?", "目的地に着きましたか？")}
        <button type="button" data-id="${selected.id}" data-op="success">${outcome("success")}</button>
        <button type="button" data-id="${selected.id}" data-op="failure">${outcome("failure")}</button></div>` : ""}
      <div class="reply">
      ${selected.referenceId ? `<small>${selected.autoReference ? tr("자동으로 정한 기준 사용 중","Automatic reference","自動で基準に設定済み") : tr("직접 지정한 기준","Manual reference","手動で設定した基準")}</small>` : ""}
      ${selected.referenceId && selected.autoReference ? `<button type="button" data-id="${selected.referenceId}" data-op="reference">${tr("기준 고정","Pin reference","基準を固定")}</button>` : ""}
      ${selected.canPin && selected.referenceId !== selected.id ? `<button type="button" data-id="${selected.id}" data-op="reference">${tr("이 기록을 화면 기준으로 지정","Use this trip as reference","この記録を画面の基準に指定")}</button>` : ""}
      ${selected.referenceId ? `<button type="button" data-id="${selected.referenceId}" data-op="unpin">${tr("이 길의 화면 기준 해제","Remove route reference","この経路の基準を解除")}</button>` : ""}
      </div>
      <details data-id="${selected.id}"${detailsOpen ? " open" : ""}><summary>${tr("이동 상세","Trip details","移動の詳細")}</summary>
      <small>${selected.legs} ${tr("구간","legs","区間")} · ${(selected.ms/1000).toFixed(1)}s · ${tr("표본","Samples","標本")} ${selected.samples} · ${tr("보정","Corrections","補正")} ${selected.changes} (${selected.delta > 0 ? "+" : ""}${selected.delta} ms)</small>
      ${selected.shortcut ? `<small>${tr("왕복 단축","Retraces trimmed","往復の短縮")} ${selected.shortcut.backtracks} · ${tr("대각선","Corners cut","斜め移動")} ${selected.shortcut.corners} · ${tr("예상 단축","Estimated saving","短縮見込み")} ${selected.shortcut.savedMs} ms</small>` : ""}
      ${terrain(selected.tiles)}
      <small>${tr("최근 이동 64회와 화면 기준 8개까지 기기에 보관합니다.","This device keeps the last 64 trips and up to 8 references.","直近64件の移動と最大8件の基準を端末に保存します。")}</small>
      </details>` : ""}
      <footer>
      ${this.confirming ? `<div class="reply">${data.pending || data.pendingTiles ? `<small>${tr("아직 보내지 않은 기록도 지워집니다.","Unsent records will also be deleted.","未送信の記録も消去されます。")}</small>` : ""}
        <button type="button" data-op="cancel">${outcome("cancelled")}</button><button type="button" data-op="clear">${tr("모두 지우기","Delete all","すべて消去")}</button></div>` :
        selected || data.problem ? `<button type="button" data-op="ask">${tr("기기 기록과 화면 기준 지우기","Clear local history & references","端末の履歴と基準を消去")}</button>` : ""}
      </footer>
      <aside class="reply">
        <strong>${shareLabel}</strong>
        ${sharing ? `<button type="button" data-op="declineSharing">${tr("공유 끄기","Stop sharing","共有を停止")}</button>` :
          `<button type="button" data-op="askSharing" aria-haspopup="dialog">${tr("공유하기","Share","共有する")}</button>`}
      </aside>
      <div class="warning" role="status">${data.problem ? tr("기록을 읽거나 저장할 수 없습니다. 경로는 계속 실행됩니다.", "History could not be read or saved. Routes still run.", "履歴を読み込めないか、保存できません。移動は続行します。") : ""}</div></section>`;
      const select = this.panel.querySelector("select");
      if (select) for (const r of data.runs) {
        const date = new Date(r.id).toLocaleString(document.documentElement.lang || "ko");
        select.add(new Option(`${date} · ${goal(r)} · ${outcome(r.result)}`, String(r.id), false, r.id === selected.id));
      }
    } catch (err) {
      this.snapshot = "";
      const warning = this.panel.querySelector(".warning") || this.panel;
      warning.textContent = String(err);
    } finally { this.updating = false; }
  }
}
customElements.define("acrux-route-learning", RouteLearning);
