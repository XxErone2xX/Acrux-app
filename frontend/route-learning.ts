import { invoke } from "@tauri-apps/api/core";

type Outcome = "unknown" | "success" | "failure" | "cast" | "dialog" | "cancelled" | "interrupted";
type Tile = { from: [number,number]; to: [number,number]; height: 0 | 1 | 2 };
type Attempt = {
  id: number; goal: "fish" | "shop" | { place: number }; result: Outcome;
  legs: number; ms: number; samples: number; changes: number; delta: number;
  shortcut?: { backtracks: number; corners: number; savedMs: number } | null;
  tiles: Tile[];
  canPin: boolean; referenceId: number | null;
};
type History = {
  enabled: boolean; shortcuts: boolean; problem: boolean; sharing: boolean; pending: number;
  shareTiles: boolean; pendingTiles: number; reviewedTiles: number; runs: Attempt[];
};

function tr(ko: string, en: string, ja: string) {
  const lang = document.documentElement.lang;
  return lang.startsWith("ja") ? ja : lang.startsWith("en") ? en : ko;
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
  return `<details><summary>${tr("타일 높이 후보","Tile candidates","タイルの高さ候補")} · ${tiles.length}</summary>
    <small>${tr("스폰 기준 마이너 타일입니다. 후보는 이동에 적용되지 않습니다.",
      "Minor tiles from spawn. Candidates do not change movement.",
      "スポーン基準の小タイルです。候補は移動に反映されません。")}</small>
    ${tiles.map(t => `<div>(${t.from.join(", ")}) → (${t.to.join(", ")}) · ${t.height} ${labels[t.height]}</div>`).join("")}</details>`;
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
      const ok = data.runs.filter(r => ["cast","dialog","success"].includes(r.result)).length;
      const failed = data.runs.filter(r => r.result === "failure").length;
      const pending = data.runs.filter(r => r.result === "unknown").length;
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
        aside{margin-top:12px;padding-top:12px;border-top:1px solid #8884}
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
      <p>${tr("성공 기록을 화면 기준으로 직접 지정하면 같은 길에서 걷는 시간을 조금 조정합니다. 결과를 표시해도 기준은 바뀌지 않으며, 화면이 달라도 계속 이동합니다.",
        "Choose a successful run as a reference to fine-tune walking time. Labels never change it. Movement continues without a match.",
        "成功した履歴を基準に指定すると歩行時間を微調整します。結果の入力で基準は変わりません。画面が違っても移動します。")}</p>
      <div class="summary"><span>${outcome("success")} ${ok}</span><span>${outcome("failure")} ${failed}</span><span>${outcome("unknown")} ${pending}</span></div>
      ${selected ? `<select aria-label="${tr("이동 기록","Route history","移動履歴")}"></select>
      <small>${selected.legs} ${tr("구간","legs","区間")} · ${(selected.ms/1000).toFixed(1)}s · ${tr("표본","Samples","標本")} ${selected.samples} · ${tr("보정","Corrections","補正")} ${selected.changes} (${selected.delta > 0 ? "+" : ""}${selected.delta} ms)</small>
      ${selected.shortcut ? `<small>${tr("왕복 단축","Retraces trimmed","往復の短縮")} ${selected.shortcut.backtracks} · ${tr("대각선","Corners cut","斜め移動")} ${selected.shortcut.corners} · ${tr("예상 단축","Estimated saving","短縮見込み")} ${selected.shortcut.savedMs} ms</small>` : ""}
      ${terrain(selected.tiles)}
      ${selected.result === "unknown" ? `<div class="reply">${tr("목적지에 도착했나요?", "Did you reach the destination?", "目的地に着きましたか？")}
        <button type="button" data-id="${selected.id}" data-op="success">${outcome("success")}</button>
        <button type="button" data-id="${selected.id}" data-op="failure">${outcome("failure")}</button></div>` : ""}
      <div class="reply">
      ${selected.canPin && selected.referenceId !== selected.id ? `<button type="button" data-id="${selected.id}" data-op="reference">${tr("화면 기준으로 지정","Use as reference","画面の基準に指定")}</button>` : ""}
      ${selected.referenceId ? `<button type="button" data-id="${selected.referenceId}" data-op="unpin">${tr("이 길의 화면 기준 해제","Remove route reference","この経路の基準を解除")}</button>` : ""}
      </div>` : ""}
      <footer><small>${tr("기기 기록 64회 · 화면 기준 8개","64 local runs · 8 references","端末内の履歴64件 · 基準8件")}</small>
      ${this.confirming ? `<div class="reply"><button type="button" data-op="cancel">${outcome("cancelled")}</button><button type="button" data-op="clear">${tr("모두 지우기","Delete all","すべて消去")}</button></div>` :
        selected || data.problem ? `<button type="button" data-op="ask">${tr("기기 기록과 화면 기준 지우기","Clear local history & references","端末の履歴と基準を消去")}</button>` : ""}
      </footer>
      <aside>
      <strong>${tr("공통 모델 개선용 결과 공유 · 선택","Share results to improve the shared model · Optional","共通モデル改善用の結果共有 · 任意")}</strong>
      <p>${tr("동의 후 시작한 이동의 확정 결과, 목적지 종류, OS·빌드, 시간과 보정·지름길 통계만 Acrux 서버에 전송합니다. 원본 화면, 화면 특징값, 좌표와 계정 정보는 보내지 않습니다.",
        "Only confirmed outcomes for new runs, destination type, OS, build, timing, correction and shortcut statistics go to Acrux. No images, screen fingerprints, coordinates or account data.",
        "同意後の移動の確定結果、目的地の種類、OS・ビルド、時間と補正・近道の統計だけをAcruxに送信します。画像・画面特徴・座標・アカウント情報は送りません。")}</p>
      <small>${tr("서버 보관은 최대 90일입니다. 동의를 철회하면 대기 중인 전송도 취소됩니다.",
        "Stored for up to 90 days. Withdrawing consent also cancels queued uploads.",
        "サーバーでの保存は最長90日です。同意を撤回すると送信待ちの分も取り消されます。")}</small>
      ${data.sharing ? `<div class="reply"><button type="button" data-op="withdraw">${tr("공유 동의 철회","Withdraw consent","同意を撤回")}</button><small>${tr("전송 대기","Queued","送信待ち")} ${data.pending}</small></div>` :
        `<button type="button" data-op="share">${tr("동의하고 결과 공유","Agree and share results","同意して結果を共有")}</button>`}
      </aside>
      <aside>
      <strong>${tr("타일 후보 공유 · 별도 선택","Share tile candidates · Separate opt-in","タイル候補の共有 · 個別に選択")}</strong>
      <p>${tr("화면 보정을 켜면 이동과 화면 변화로 후보를 찾습니다. 지름길에는 검증된 공통 자료만 적용합니다.",
        "With correction on, movement and screen changes suggest candidates. Only reviewed data affects shortcuts.",
        "画面補正がオンのとき、移動と画面の変化から候補を探します。近道には検証済みの共通データだけを使います。")}</p>
      <small>${tr("검증된 공통 구간","Reviewed transitions","検証済み区間")} ${data.reviewedTiles}</small>
      <p>${tr("별도 동의 후 시작해 결과가 확정된 이동에서 스폰 기준 출발·도착 타일 좌표와 높이 후보(0·1·2)를 최대 8개씩 Acrux에 보냅니다. 화면과 계정 정보는 보내지 않습니다.",
        "For new labelled runs, send up to 8 pairs of spawn-relative tile coordinates and height candidates (0, 1, 2) to Acrux. No images or account details.",
        "個別同意後に開始し結果が確定した移動ごとに、スポーン基準の出発・到着タイルの座標と高さ候補（0・1・2）を最大8件Acruxに送信します。画像やアカウント情報は送りません。")}</p>
      <small>${tr("서버 보관은 최대 90일입니다. 철회하면 대기 중인 후보 전송도 취소됩니다.",
        "Stored for up to 90 days. Withdrawing cancels queued tile uploads.",
        "保存は最長90日です。撤回すると送信待ちの候補も取り消されます。")}</small>
      ${data.shareTiles ? `<div class="reply"><button type="button" data-op="withdrawTiles">${tr("타일 공유 철회","Stop sharing tiles","タイル共有を撤回")}</button><small>${tr("전송 대기","Queued","送信待ち")} ${data.pendingTiles}</small></div>` :
        `<button type="button" data-op="shareTiles">${tr("동의하고 타일 후보 공유","Agree and share tile candidates","同意してタイル候補を共有")}</button>`}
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
