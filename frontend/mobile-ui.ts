type Origin = "page" | "drawer";
export function swipeAction(origin: Origin, x: number, dx: number, dy: number) {
  if (Math.abs(dx) < 56 || Math.abs(dx) < Math.abs(dy) * 1.5) return null;
  if (origin === "page" && x <= 72 && dx > 0) return "open";
  return origin === "drawer" && dx < 0 ? "close" : null;
}

export function onSwipe(view: HTMLElement, origin: Origin, action: () => void) {
  let start: { x: number; y: number } | undefined;
  view.addEventListener("touchstart", event => {
    start = undefined;
    const target = event.target as Element;
    if (event.touches.length !== 1 || target.closest("#jumps, input, select, textarea, [contenteditable], acrux-route-learning")) return;
    const first = event.touches[0];
    start = { x: first.clientX, y: first.clientY };
  }, { passive: true });
  view.addEventListener("touchcancel", () => { start = undefined; }, { passive: true });
  view.addEventListener("touchend", event => {
    if (!start) return;
    const point = event.changedTouches[0];
    const result = swipeAction(origin, start.x, point.clientX - start.x, point.clientY - start.y);
    start = undefined;
    if (result) action();
  }, { passive: true });
}

export function onBackdrop(dialog: HTMLDialogElement, close: () => void) {
  dialog.addEventListener("click", event => {
    if (event.target !== dialog) return;
    const rect = dialog.getBoundingClientRect();
    if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) close();
  });
}

let pendingScroll: ResizeObserver | undefined;
export function positionPage(scroll: HTMLElement, top: number) {
  pendingScroll?.disconnect();
  pendingScroll = undefined;
  scroll.scrollTop = top;
  const initial = scroll.scrollTop;
  // The last card loads separately. Until it has a height the browser clamps scrollTop.
  const history = scroll.querySelector<HTMLElement>("acrux-route-learning");
  if (!history || history.offsetHeight || initial >= top) return;
  pendingScroll = new ResizeObserver((_, observer) => {
    if (observer !== pendingScroll || (history.isConnected && !history.offsetHeight)) return;
    observer.disconnect();
    pendingScroll = undefined;
    if (scroll.isConnected && scroll.scrollTop === initial) scroll.scrollTop = top;
  });
  pendingScroll.observe(history);
}
