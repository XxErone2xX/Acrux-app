import "./finder.css";

// Only index labels supplied by the app. Inputs, logs, account names and
// server links never become part of the index or the search history.
export interface Destination {
  title: string;
  group: string;
  keywords?: string;
  open: () => void;
}

const normalize = (s: string) => s.normalize("NFKC").toLowerCase().replace(/[\s·/_.-]+/gu, "");

export function matches(entries: Destination[], query: string) {
  const key = normalize(query);
  if (!key) return entries;
  const words = query.split(/\s+/).map(normalize).filter(Boolean);
  const ranked = [];
  for (const entry of entries) {
    const title = normalize(entry.title);
    const terms = normalize([entry.group, entry.title, entry.keywords].join(" "));
    const score = title === key ? 0 : title.startsWith(key) ? 1 : title.includes(key) ? 2
      : terms.includes(key) ? 3 : words.every(word => terms.includes(word)) ? 4 : -1;
    if (score >= 0) ranked.push({ entry, score });
  }
  return ranked.sort((a, b) => a.score - b.score).map(hit => hit.entry);
}

export function openFinder(entries: Destination[]) {
  if (document.querySelector("dialog[open]")) return;
  const lang = document.documentElement.lang;
  const [title, hint, close, empty] = lang === "ja"
    ? ["機能を探す", "例：釣り、経路、ログ", "閉じる", "一致する機能がありません。短い単語で検索してください。"]
    : lang === "en"
      ? ["Find a feature", "Try fishing, routes or logs", "Close", "No matches. Try a shorter search."]
      : ["기능 찾기", "낚시, 길 기록, 로그 등", "닫기", "검색 결과가 없습니다. 더 짧은 단어로 찾아보세요."];
  const dialog = document.createElement("dialog");
  dialog.id = "feature-finder";
  dialog.setAttribute("aria-label", title);
  dialog.setAttribute("data-notr", "");
  dialog.innerHTML = `<div class="finder-field"><input type="search" aria-label="${title}"
    autocomplete="off" spellcheck="false" enterkeyhint="go" placeholder="${hint}" autofocus>
    <button type="button">${close}</button></div><div class="finder-results"></div>`;
  const field = dialog.querySelector("input")!;
  const results = dialog.querySelector<HTMLElement>(".finder-results")!;
  const dismiss = () => { dialog.close(); dialog.remove(); };
  dialog.querySelector("button")!.onclick = dismiss;
  dialog.oncancel = event => { event.preventDefault(); dismiss(); };
  dialog.onclick = event => { if (event.target === dialog) dismiss(); };
  function renderResults() {
    const fragment = document.createDocumentFragment();
    for (const entry of matches(entries, field.value)) {
      const row = document.createElement("button");
      row.type = "button";
      const group = document.createElement("small");
      group.textContent = entry.group;
      row.append(entry.title, group);
      row.onclick = () => { dismiss(); entry.open(); };
      fragment.append(row);
    }
    if (!fragment.childElementCount) {
      const message = document.createElement("p");
      message.setAttribute("role", "status");
      message.textContent = empty;
      fragment.append(message);
    }
    results.replaceChildren(fragment);
    results.scrollTop = 0;
  }
  field.oninput = renderResults;
  dialog.onkeydown = event => {
    // Legacy desktop listens for Esc and arrow keys on the whole page.
    event.stopPropagation();
    if (event.isComposing || event.keyCode === 229) return;
    const first = results.querySelector("button");
    if (event.key === "Escape") {
      event.preventDefault();
      dismiss();
    } else if (event.key === "Enter" && event.target === field) {
      event.preventDefault();
      first?.click();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const selected = document.activeElement;
      const next = event.key === "ArrowDown"
        ? selected === field ? first : selected?.nextElementSibling
        : selected === field ? results.querySelector("button:last-child") : selected?.previousElementSibling;
      (next instanceof HTMLButtonElement ? next : field).focus();
    }
  };
  renderResults();
  document.body.append(dialog);
  dialog.showModal();
}
