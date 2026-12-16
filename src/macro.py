# -*- coding: utf-8 -*-
"""
로블록스 조작 도구 (키·마우스 입력, 창 찾기, 화면 캡처, OCR)
- 키 입력 / 마우스: 윈도우 SendInput (로블록스가 받도록 하드웨어 스캔코드 방식)
- 좌표: 로블록스 창 안쪽(클라이언트 영역) 기준 비율(0~1) → 창 크기·위치가 바뀌어도 그대로 동작
- 화면 캡처: mss
- OCR: 윈도우 내장 OCR (Windows.Media.Ocr, winrt 패키지)
윈도우 전용 기능은 다른 OS 에서 불러와도 import 는 되도록 감싸둠 (테스트용)
"""
import ctypes
import os
import sys
import threading
import time
from pathlib import Path

IS_WIN = sys.platform == "win32"

if IS_WIN:
    from ctypes import wintypes
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)   # 화면 배율과 상관없이 실제 픽셀 좌표 사용
    except Exception:
        try:
            user32.SetProcessDPIAware()
        except Exception:
            pass


def _log(msg, color=""):
    try:
        import core
        core.log(msg, color)
    except Exception:
        print(msg)


# ---------------------------------------------------------------- SendInput
if IS_WIN:
    ULONG_PTR = ctypes.c_size_t

    class MOUSEINPUT(ctypes.Structure):
        _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD),
                    ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]

    class KEYBDINPUT(ctypes.Structure):
        _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD),
                    ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]

    class HARDWAREINPUT(ctypes.Structure):
        _fields_ = [("uMsg", wintypes.DWORD), ("wParamL", wintypes.WORD), ("wParamH", wintypes.WORD)]

    class _U(ctypes.Union):
        _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT), ("hi", HARDWAREINPUT)]

    class INPUT(ctypes.Structure):
        _fields_ = [("type", wintypes.DWORD), ("u", _U)]

    user32.SendInput.argtypes = (wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int)

INPUT_MOUSE, INPUT_KEYBOARD = 0, 1
KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE = 0x1, 0x2, 0x8
MOUSEEVENTF_MOVE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_VIRTUALDESK = 0x1, 0x8000, 0x4000
MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP = 0x2, 0x4
MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP = 0x8, 0x10
MOUSEEVENTF_WHEEL = 0x800

# 키 이름 → 가상 키 코드
VK = {"enter": 0x0D, "esc": 0x1B, "tab": 0x09, "space": 0x20, "backspace": 0x08,
      "shift": 0x10, "ctrl": 0x11, "alt": 0x12, "win": 0x5B, "capslock": 0x14,
      "left": 0x25, "up": 0x26, "right": 0x27, "down": 0x28,
      "home": 0x24, "end": 0x23, "pageup": 0x21, "pagedown": 0x22, "insert": 0x2D, "delete": 0x2E,
      "/": 0xBF, ".": 0xBE, ",": 0xBC, "-": 0xBD, "=": 0xBB, ";": 0xBA, "'": 0xDE,
      "[": 0xDB, "]": 0xDD, "`": 0xC0, "\\": 0xDC}
for _c in "abcdefghijklmnopqrstuvwxyz":
    VK[_c] = ord(_c.upper())
for _d in "0123456789":
    VK[_d] = ord(_d)
for _n in range(1, 13):
    VK[f"f{_n}"] = 0x6F + _n
EXTENDED = {"left", "up", "right", "down", "home", "end", "pageup", "pagedown", "insert", "delete", "win"}
KEY_NAMES = sorted(VK, key=lambda k: (len(k) > 1, k))


def _send(*inputs):
    if not IS_WIN:
        return
    arr = (INPUT * len(inputs))(*inputs)
    user32.SendInput(len(inputs), arr, ctypes.sizeof(INPUT))


def _key_input(name, up):
    name = name.lower()
    vk = VK[name]
    scan = user32.MapVirtualKeyW(vk, 0)
    flags = KEYEVENTF_SCANCODE | (KEYEVENTF_KEYUP if up else 0) | (KEYEVENTF_EXTENDEDKEY if name in EXTENDED else 0)
    return INPUT(type=INPUT_KEYBOARD, u=_U(ki=KEYBDINPUT(0, scan, flags, 0, 0)))


def key_tap(name, hold_ms=40):
    if not IS_WIN:
        return
    _send(_key_input(name, False))
    time.sleep(max(0, hold_ms) / 1000)
    _send(_key_input(name, True))


def key_down(name):
    """키 누른 채로 두기 (key_up 으로 뗌)"""
    if not IS_WIN:
        return
    _send(_key_input(name, False))


def key_up(name):
    """키 떼기 (이동 키가 눌린 채 남지 않게)"""
    if not IS_WIN:
        return
    _send(_key_input(name, True))


def key_combo(names, hold_ms=40):
    """여러 키 동시 입력 (Ctrl+L 등): 앞 키들을 차례로 누른 채 마지막 키 → 거꾸로 뗌"""
    if not IS_WIN:
        return
    names = [n.lower() for n in names]
    for n in names:
        _send(_key_input(n, False))
        time.sleep(0.015)
    time.sleep(max(0, hold_ms) / 1000)
    for n in reversed(names):
        _send(_key_input(n, True))
        time.sleep(0.015)


def _mouse(flags, dx=0, dy=0, data=0):
    return INPUT(type=INPUT_MOUSE, u=_U(mi=MOUSEINPUT(dx, dy, data, flags, 0, 0)))


def move_to(x, y):
    """화면 절대 좌표(픽셀)로 이동. 로블록스가 위치를 인식하도록 1픽셀 흔들어줌"""
    if not IS_WIN:
        return
    vx, vy = user32.GetSystemMetrics(76), user32.GetSystemMetrics(77)
    vw, vh = user32.GetSystemMetrics(78), user32.GetSystemMetrics(79)
    nx = int((x - vx) * 65535 / max(1, vw - 1))
    ny = int((y - vy) * 65535 / max(1, vh - 1))
    f = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK
    _send(_mouse(f, nx, ny))
    time.sleep(0.01)
    _send(_mouse(MOUSEEVENTF_MOVE, 1, 0))
    _send(_mouse(MOUSEEVENTF_MOVE, -1, 0))


# 사람처럼 클릭 (모드가 켤 수 있음): on = 부드럽게 이동 + 누르는 시간 랜덤 / jitter = 클릭 위치 랜덤 범위(px)
HUMAN = {"on": False, "jitter": 0}


def _abs_move(x, y):
    vx, vy = user32.GetSystemMetrics(76), user32.GetSystemMetrics(77)
    vw, vh = user32.GetSystemMetrics(78), user32.GetSystemMetrics(79)
    f = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK
    _send(_mouse(f, int((x - vx) * 65535 / max(1, vw - 1)), int((y - vy) * 65535 / max(1, vh - 1))))


def human_move(x, y):
    """지금 위치에서 목표까지 살짝 휘어진 길로 0.04~0.14초 동안 부드럽게 이동 (사람 손처럼 시작·끝은 느리게)"""
    if not IS_WIN:
        return
    import math
    import random
    sx, sy = cursor_pos()
    dist = math.hypot(x - sx, y - sy)
    if dist >= 3:
        steps = int(min(14, max(4, dist / 60)))
        dur = min(0.14, 0.04 + dist / 6000)
        bend = random.uniform(-0.08, 0.08) * dist
        mx, my = (sx + x) / 2 - (y - sy) / max(dist, 1) * bend, (sy + y) / 2 + (x - sx) / max(dist, 1) * bend
        for i in range(1, steps):
            t = i / steps
            e = t * t * (3 - 2 * t)
            bx = (1 - e) ** 2 * sx + 2 * (1 - e) * e * mx + e * e * x
            by = (1 - e) ** 2 * sy + 2 * (1 - e) * e * my + e * e * y
            _abs_move(bx, by)
            time.sleep(dur / steps)
    move_to(x, y)


def click(x, y, button="left", hold_ms=30):
    j = int(HUMAN.get("jitter") or 0)
    if j > 0:
        import random
        x, y = x + random.randint(-j, j), y + random.randint(-j, j)
    if HUMAN.get("on"):
        import random
        human_move(x, y)
        hold_ms = random.randint(max(20, hold_ms - 10), hold_ms + 40)
    else:
        move_to(x, y)
    time.sleep(0.03)
    down, up = (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) if button == "right" else \
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    _send(_mouse(down))
    time.sleep(max(0, hold_ms) / 1000)
    _send(_mouse(up))


def mouse_click_here(button="left", hold_ms=25):
    """마우스를 움직이지 않고 지금 자리에서 바로 클릭 (자동 낚시 릴링처럼 빠르게 연속으로 누를 때)"""
    down, up = (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) if button == "right" else \
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    _send(_mouse(down))
    time.sleep(max(0, hold_ms) / 1000)
    _send(_mouse(up))


def mouse_button(button="right", down=True):
    """마우스 버튼 누르기 / 떼기 (드래그용)"""
    if not IS_WIN:
        return
    if button == "right":
        f = MOUSEEVENTF_RIGHTDOWN if down else MOUSEEVENTF_RIGHTUP
    else:
        f = MOUSEEVENTF_LEFTDOWN if down else MOUSEEVENTF_LEFTUP
    _send(_mouse(f))


def move_rel(dx, dy):
    """마우스를 지금 자리에서 dx, dy 만큼 (게임 카메라 돌리기 — 우클릭 드래그 등)"""
    if not IS_WIN:
        return
    _send(_mouse(MOUSEEVENTF_MOVE, int(dx), int(dy)))


def scroll(amount):
    _send(_mouse(MOUSEEVENTF_WHEEL, data=ctypes.c_uint32(int(amount) * 120).value))


def type_text(text, gap_ms=20):
    """영문/숫자/기호 위주. 한글 등은 유니코드 방식으로 보냄"""
    if not IS_WIN:
        return
    for ch in text:
        k = ch.lower()
        if k in VK and (len(k) == 1):
            if ch.isupper():
                _send(_key_input("shift", False))
            key_tap(k, 15)
            if ch.isupper():
                _send(_key_input("shift", True))
        else:
            code = ord(ch)
            _send(INPUT(type=INPUT_KEYBOARD, u=_U(ki=KEYBDINPUT(0, code, 0x4, 0, 0))),
                  INPUT(type=INPUT_KEYBOARD, u=_U(ki=KEYBDINPUT(0, code, 0x4 | KEYEVENTF_KEYUP, 0, 0))))
        time.sleep(gap_ms / 1000)


CF_UNICODETEXT, GMEM_MOVEABLE = 13, 0x0002
if IS_WIN:
    _k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    _k32.GlobalAlloc.argtypes = (wintypes.UINT, ctypes.c_size_t)
    _k32.GlobalAlloc.restype = ctypes.c_void_p
    _k32.GlobalLock.argtypes = (ctypes.c_void_p,)
    _k32.GlobalLock.restype = ctypes.c_void_p
    _k32.GlobalUnlock.argtypes = (ctypes.c_void_p,)
    _k32.GlobalFree.argtypes = (ctypes.c_void_p,)
    _k32.GlobalFree.restype = ctypes.c_void_p
    user32.OpenClipboard.argtypes = (wintypes.HWND,)
    user32.GetClipboardData.argtypes = (wintypes.UINT,)
    user32.GetClipboardData.restype = ctypes.c_void_p
    user32.SetClipboardData.argtypes = (wintypes.UINT, ctypes.c_void_p)
    user32.SetClipboardData.restype = ctypes.c_void_p


def _open_clipboard():
    for _ in range(20):                       # 다른 프로그램이 잡고 있으면 잠깐 기다렸다 다시
        if user32.OpenClipboard(None):
            return True
        time.sleep(0.01)
    return False


def get_clipboard():
    """지금 클립보드의 글자 (글자가 아니거나 못 읽으면 None)"""
    if not IS_WIN or not _open_clipboard():
        return None
    try:
        h = user32.GetClipboardData(CF_UNICODETEXT)
        if not h:
            return None
        p = _k32.GlobalLock(h)
        if not p:
            return None
        try:
            return ctypes.wstring_at(p)
        finally:
            _k32.GlobalUnlock(h)
    finally:
        user32.CloseClipboard()


def set_clipboard(text):
    if not IS_WIN:
        return False
    data = ctypes.create_unicode_buffer(str(text))
    size = ctypes.sizeof(data)
    h = _k32.GlobalAlloc(GMEM_MOVEABLE, size)
    if not h:
        return False
    p = _k32.GlobalLock(h)
    if not p:
        _k32.GlobalFree(h)
        return False
    ctypes.memmove(p, data, size)
    _k32.GlobalUnlock(h)
    if not _open_clipboard():
        _k32.GlobalFree(h)
        return False
    try:
        user32.EmptyClipboard()
        if not user32.SetClipboardData(CF_UNICODETEXT, h):
            _k32.GlobalFree(h)
            return False
        return True                           # 성공하면 메모리는 윈도우가 관리
    finally:
        user32.CloseClipboard()


def paste_text(text):
    """입력칸에 글자를 한 번에 넣기: 클립보드에 넣고 Ctrl+V
    한 글자씩 치는 것보다 빠르고, 글자가 빠지거나 순서가 꼬이지 않음.
    원래 클립보드 글자는 붙여넣은 뒤 되돌려 둠. 클립보드를 못 쓰면 한 글자씩 입력으로 대신함"""
    if not IS_WIN:
        return
    text = str(text)
    old = get_clipboard()
    if not set_clipboard(text):
        type_text(text)
        return
    time.sleep(0.05)
    key_combo(["ctrl", "v"], 30)
    time.sleep(0.35)                          # 게임이 붙여넣기를 처리할 시간 (이후 엔터)
    if old is not None and old != text:
        set_clipboard(old)


def key_down_now(name):
    """지금 그 키가 눌려 있는지 (정지 단축키, 위치 지정용)"""
    if not IS_WIN:
        return False
    return bool(user32.GetAsyncKeyState(VK[name.lower()]) & 0x8000)


def mouse_down_now(button="left"):
    """지금 마우스 버튼이 눌려 있는지 (길 기록용)"""
    if not IS_WIN:
        return False
    return bool(user32.GetAsyncKeyState(0x01 if button == "left" else 0x02) & 0x8000)


def cursor_pos():
    if not IS_WIN:
        return 0, 0
    pt = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(pt))
    return pt.x, pt.y


# ---------------------------------------------------------------- 로블록스 창
def roblox_window():
    """로블록스 게임 창 핸들 (없으면 None)
    제목이 'Roblox' 인 '보이는' 창 중에서 로블록스 클라이언트 창(WINDOWSCLIENT)을 우선, 가장 큰 것
    (모든 창을 파이썬으로 하나씩 보지 않고, 윈도우가 제목이 'Roblox' 인 창만 골라 줌 → 훨씬 가벼움)"""
    if not IS_WIN:
        return None
    fw = user32.FindWindowExW
    if not getattr(fw, "_acrux", False):
        fw.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
        fw.restype = wintypes.HWND
        fw._acrux = True
    found, h, hidden = [], None, None
    try:
        for _ in range(64):
            h = fw(None, h, None, "Roblox")
            if not h:
                break
            if not user32.IsWindowVisible(h):
                hidden = hidden or h
                continue
            cls = ctypes.create_unicode_buffer(64)
            user32.GetClassNameW(h, cls, 64)
            rc = wintypes.RECT()
            user32.GetClientRect(h, ctypes.byref(rc))
            found.append((cls.value == "WINDOWSCLIENT", (rc.right - rc.left) * (rc.bottom - rc.top), h))
    except Exception:
        pass
    if found:
        found.sort(reverse=True)
        return found[0][2]
    return hidden or None                    # 예전처럼: 보이는 창이 없으면 제목만 맞는 창이라도


def _exe_of(hwnd):
    """창을 만든 프로그램 이름 (예: Discord.exe)"""
    try:
        pid = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        k32 = ctypes.windll.kernel32
        h = k32.OpenProcess(0x1000, False, pid.value)          # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return ""
        try:
            buf = ctypes.create_unicode_buffer(520)
            n = wintypes.DWORD(520)
            if k32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n)):
                return os.path.basename(buf.value)
        finally:
            k32.CloseHandle(h)
    except Exception:
        pass
    return ""


def list_windows():
    """화면에 보이는 창 목록 [{title, exe}] (제목 있는 것만)"""
    if not IS_WIN:
        return []
    out = []
    proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def cb(h, _):
        try:
            if user32.IsWindowVisible(h) and not user32.GetWindow(h, 4):     # 4 = GW_OWNER (팝업 제외)
                n = user32.GetWindowTextLengthW(h)
                if n:
                    buf = ctypes.create_unicode_buffer(n + 1)
                    user32.GetWindowTextW(h, buf, n + 1)
                    out.append({"hwnd": h, "title": buf.value, "exe": _exe_of(h)})
        except Exception:
            pass
        return True
    try:
        user32.EnumWindows(proc(cb), 0)
    except Exception:
        pass
    return out


def find_window(title="", exe=""):
    """제목에 title 이 들어가거나 / 프로그램 이름이 exe 인 보이는 창 (대소문자 무시)"""
    t, e = (title or "").strip().lower(), (exe or "").strip().lower()
    if not t and not e:
        return None
    for w in list_windows():
        if (not e or w["exe"].lower() == e) and (not t or t in w["title"].lower()):
            return w["hwnd"]
    return None


_WIN_CACHE = [0.0, None]    # (확인 시각, 핸들)


def roblox_window_cached(max_age=1.0):
    """자주 부르는 곳용: 1초 안에 찾은 창이 아직 살아 있으면 그대로 사용 (창 전체 검색을 줄임)"""
    if not IS_WIN:
        return None
    t, h = _WIN_CACHE
    if time.time() - t < max_age:
        if h is None:
            return None                       # 방금 찾아봤는데 없었음 → 다시 찾지 않음 (로블록스가 꺼져 있을 때 계속 찾던 것)
        if user32.IsWindow(h) and user32.IsWindowVisible(h):
            return h
    h = roblox_window()
    _WIN_CACHE[0], _WIN_CACHE[1] = time.time(), h
    return h


class fast_timing:
    """with fast_timing(): 동안만 윈도우 타이머를 1ms 단위로 + 이 프로그램 우선순위를 '높음'으로
    (컴퓨터가 바쁠 때 클릭 간격이 밀리는 것을 줄임 · 끝나면 원래대로)
    priority=False: 타이머만 (오래 도는 작업은 우선순위를 올리면 로블록스와 CPU 를 다퉈서 게임이 버벅임)"""

    def __init__(self, priority=True):
        self.priority = priority

    def __enter__(self):
        self.ok_timer = self.ok_prio = False
        if not IS_WIN:
            return self
        try:
            self.ok_timer = ctypes.windll.winmm.timeBeginPeriod(1) == 0
        except Exception:
            pass
        if not self.priority:
            return self
        try:
            k32 = ctypes.windll.kernel32
            proc = k32.GetCurrentProcess()
            self.old_prio = k32.GetPriorityClass(proc)
            self.ok_prio = bool(k32.SetPriorityClass(proc, 0x80))          # HIGH_PRIORITY_CLASS
            k32.SetThreadPriority(k32.GetCurrentThread(), 2)                # THREAD_PRIORITY_HIGHEST
        except Exception:
            pass
        return self

    def __exit__(self, *exc):
        if not IS_WIN:
            return False
        try:
            k32 = ctypes.windll.kernel32
            k32.SetThreadPriority(k32.GetCurrentThread(), 0)
            if self.ok_prio:
                k32.SetPriorityClass(k32.GetCurrentProcess(), self.old_prio or 0x20)   # 원래대로 (기본 NORMAL)
        except Exception:
            pass
        try:
            if self.ok_timer:
                ctypes.windll.winmm.timeEndPeriod(1)
        except Exception:
            pass
        return False


def client_rect(hwnd):
    """창 안쪽 영역의 화면 좌표 (left, top, width, height)"""
    if not IS_WIN or not hwnd:
        return None
    rc = wintypes.RECT()
    if not user32.GetClientRect(hwnd, ctypes.byref(rc)):
        return None
    pt = wintypes.POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(pt))
    return pt.x, pt.y, rc.right - rc.left, rc.bottom - rc.top


def is_foreground(hwnd):
    return IS_WIN and bool(hwnd) and user32.GetForegroundWindow() == hwnd


def idle_seconds():
    """컴퓨터에 마지막으로 키보드 · 마우스 입력이 들어온 뒤 지난 시간 (초) — 매크로가 보낸 입력도 포함"""
    if not IS_WIN:
        return 0.0
    import ctypes

    class LASTINPUTINFO(ctypes.Structure):
        _fields_ = [("cbSize", ctypes.c_uint), ("dwTime", ctypes.c_uint)]
    li = LASTINPUTINFO()
    li.cbSize = ctypes.sizeof(li)
    if not user32.GetLastInputInfo(ctypes.byref(li)):
        return 0.0
    now = ctypes.windll.kernel32.GetTickCount() & 0xFFFFFFFF
    return ((now - li.dwTime) & 0xFFFFFFFF) / 1000.0


def foreground():
    """지금 맨 앞에 있는 창 (Acrux 화면으로 다시 돌아올 때 씀)"""
    return user32.GetForegroundWindow() if IS_WIN else None


def focus_back(hwnd):
    """foreground() 로 기억해 둔 창(Acrux 화면)으로 돌아옴 · 로블록스였으면 그대로"""
    if hwnd and hwnd != roblox_window_cached(5.0):
        focus(hwnd)


def focus(hwnd, wait=0.0, click=False):
    """로블록스 창을 맨 앞으로. 이미 앞에 있으면 아무것도 안 함. wait: 앞으로 가져왔을 때 화면이 바뀔 시간
    click: 키 입력이 들어가야 할 때 (이동 · 길 기록) — 앞으로 가져온 뒤 창 제목 줄을 한 번 눌러 확실히 입력을 받게 함
    (윈도우가 다른 프로그램이 창을 앞으로 가져오는 걸 막거나, 로블록스가 앞에 와도 사용자가 한 번 누르기 전엔 키를 안 받을 때가 있음)
    → 앞으로 가져왔으면 True"""
    if not IS_WIN or not hwnd:
        return False
    if is_foreground(hwnd) and not user32.IsIconic(hwnd):
        return False
    try:
        if user32.IsIconic(hwnd):
            user32.ShowWindow(hwnd, 9)        # 최소화 상태면 복원
        # 다른 프로그램이 앞에 있어도 가져올 수 있도록 alt 를 한 번 눌렀다 뗌
        _send(_key_input("alt", False), _key_input("alt", True))
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
        for _ in range(15):                   # 실제로 앞으로 올 때까지 최대 0.3초
            if is_foreground(hwnd):
                break
            time.sleep(0.02)
        if not is_foreground(hwnd):
            _force_foreground(hwnd)           # 지금 앞에 있는 창의 입력을 잠깐 같이 써서 앞으로
        if click:
            _activate_click(hwnd)
        for _ in range(25):
            if is_foreground(hwnd):
                break
            time.sleep(0.02)
        if wait:
            time.sleep(wait)
    except Exception:
        pass
    return is_foreground(hwnd)


def _force_foreground(hwnd):
    """AttachThreadInput: 지금 앞에 있는 창의 스레드에 잠깐 붙어서 SetForegroundWindow 가 막히지 않게"""
    k32 = ctypes.windll.kernel32
    fg = user32.GetForegroundWindow()
    me = k32.GetCurrentThreadId()
    other = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    target = user32.GetWindowThreadProcessId(hwnd, None)
    attached = []
    try:
        for t in {other, target}:
            if t and t != me and user32.AttachThreadInput(me, t, True):
                attached.append(t)
        user32.ShowWindow(hwnd, 5)            # SW_SHOW
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
        user32.SetActiveWindow(hwnd)
        user32.SetFocus(hwnd)
    finally:
        for t in attached:
            user32.AttachThreadInput(me, t, False)


def _activate_click(hwnd):
    """창 제목 줄 (게임 화면 밖) 을 한 번 눌러 사용자가 누른 것처럼 창을 활성화 · 마우스는 원래 자리로
    전체 화면이라 제목 줄이 없으면 안 누름 (게임 화면을 누르면 게임 안에서 뭔가 눌릴 수 있어서)"""
    rc = wintypes.RECT()
    if not user32.GetWindowRect(hwnd, ctypes.byref(rc)):
        return
    cr = client_rect(hwnd)
    if not cr or cr[1] - rc.top < 8:          # 제목 줄이 없음 (전체 화면 · 테두리 없는 창)
        return
    x, y = rc.left + max(60, (rc.right - rc.left) // 3), (rc.top + cr[1]) // 2
    old = cursor_pos()
    move_to(x, y)
    time.sleep(0.03)
    _send(_mouse(MOUSEEVENTF_LEFTDOWN))
    time.sleep(0.03)
    _send(_mouse(MOUSEEVENTF_LEFTUP))
    time.sleep(0.05)
    move_to(*old)


def to_screen(rx, ry, rect):
    left, top, w, h = rect
    return int(left + rx * w), int(top + ry * h)


def to_ratio(x, y, rect):
    left, top, w, h = rect
    return round((x - left) / max(1, w), 4), round((y - top) / max(1, h), 4)


def pick_point(key="f8", timeout=30.0, stop=None):
    """마우스를 원하는 곳에 두고 key 를 누르면 그 위치를 로블록스 창 기준 비율로 반환"""
    end = time.time() + timeout
    while key_down_now(key):          # 이미 눌려 있으면 뗄 때까지
        time.sleep(0.02)
    while time.time() < end:
        if stop and stop.is_set():
            return None
        if key_down_now(key):
            x, y = cursor_pos()
            hwnd = roblox_window()
            rect = client_rect(hwnd)
            while key_down_now(key):
                time.sleep(0.02)
            if not rect:
                return {"error": "로블록스 창을 찾을 수 없음"}
            rx, ry = to_ratio(x, y, rect)
            return {"x": rx, "y": ry}
        time.sleep(0.02)
    return {"error": "시간 초과"}


# ---------------------------------------------------------------- 드래그로 영역 지정
# 위치 지정 창 · 파일 선택 창 안내 글자 (앱이 ACRUX_LANG 로 화면 언어를 넘겨줌)
_LANG = os.environ.get("ACRUX_LANG", "ko")
_UI_FONT = {"ko": "Malgun Gothic", "en": "Segoe UI", "ja": "Yu Gothic UI"}
GAME_FONT = "ONE Mobile POP"       # 게임 화면 위 글자 (현재 행동 · 안내 띠 · 위치 지정) — fonts/ONEMobilePOP.otf
_GAME_FONT_OK = None


def game_font():
    """게임 화면 위 글자 글꼴 → (글꼴 이름, 굵게 할지)
    앱 안의 글꼴 파일을 이 프로세스에서만 쓰게 등록 (설치 안 함) · 못 하면 언어별 기본 글꼴 (굵게)"""
    global _GAME_FONT_OK
    if _GAME_FONT_OK is None:
        _GAME_FONT_OK = False
        if IS_WIN:
            dirs = [Path(__file__).resolve().parent, Path(getattr(sys, "_MEIPASS", "") or ".")]
            f = next((d / "fonts" / "ONEMobilePOP.otf" for d in dirs if (d / "fonts" / "ONEMobilePOP.otf").is_file()), None)
            try:
                _GAME_FONT_OK = bool(f) and ctypes.windll.gdi32.AddFontResourceExW(str(f), 0x10, None) > 0   # FR_PRIVATE
            except Exception:
                _GAME_FONT_OK = False
    if _GAME_FONT_OK:
        return GAME_FONT, False
    return _UI_FONT.get(_LANG, "Malgun Gothic"), True
_GUIDE = {
    "ko": {"point": "클릭할 위치를 한 번 클릭   ·   Esc 취소", "region": "드래그로 OCR 영역 선택   ·   Esc 취소",
           "file": "실행할 프로그램 선택", "prog": "프로그램", "all": "모든 파일"},
    "en": {"point": "Click the position once   ·   Esc to cancel", "region": "Drag to select the OCR area   ·   Esc to cancel",
           "file": "Choose a program to run", "prog": "Programs", "all": "All files"},
    "ja": {"point": "クリックする位置を1回クリック   ·   Escでキャンセル", "region": "ドラッグでOCR範囲を選択   ·   Escでキャンセル",
           "file": "実行するプログラムを選択", "prog": "プログラム", "all": "すべてのファイル"},
}


_SHOWN_PATH = None      # 선택 창이 실제로 화면에 떴으면 만드는 파일 (앱이 '창이 안 뜸'을 알아채고 다시 띄우게)


def _overlay_front(root):
    """선택 창을 맨 앞으로 확실히 띄움 (로블록스 뒤에 숨거나 포커스를 못 받아서 안 보이던 문제)
    처음 3초 동안은 0.3초마다 다시 맨 앞으로 · 실제로 보이면 _SHOWN_PATH 파일을 만듦"""
    state = {"n": 0}

    def front():
        try:
            root.lift()
            root.attributes("-topmost", True)
            root.focus_force()
            if IS_WIN:
                hwnd = user32.GetAncestor(root.winfo_id(), 2) or root.winfo_id()   # GA_ROOT
                focus(hwnd)
            if _SHOWN_PATH and root.winfo_viewable() and not Path(_SHOWN_PATH).exists():
                Path(_SHOWN_PATH).write_text("1", encoding="utf-8")
        except Exception:
            pass
        state["n"] += 1
        if state["n"] < 10:
            root.after(300, front)
    root.after(30, front)


def pick_region_overlay(mode="region"):
    """로블록스 화면 위에 반투명 창을 띄우고 선택 → 창 기준 비율
    mode="region": 드래그로 영역 → {"region": [x1, y1, x2, y2]}
    mode="point":  클릭 1번으로 위치 → {"x": rx, "y": ry}
    (tkinter 를 쓰므로 별도 프로세스에서 실행: python macro.py --pick-region / --pick-point)"""
    import base64
    import tkinter as tk
    import mss
    import mss.tools

    hwnd = roblox_window()
    rect = client_rect(hwnd)
    if not rect or rect[2] < 10 or rect[3] < 10:
        return {"error": "로블록스 창을 찾을 수 없음"}
    focus(hwnd, wait=0.35)                # 로블록스가 앞으로 나온 뒤 캡처
    left, top, w, h = rect
    with mss.mss() as s:
        shot = s.grab({"left": left, "top": top, "width": w, "height": h})
        png = mss.tools.to_png(shot.rgb, shot.size)

    result = {"error": "취소됨"}
    root = tk.Tk()
    root.overrideredirect(True)
    root.attributes("-topmost", True)
    root.geometry(f"{w}x{h}+{left}+{top}")
    cv = tk.Canvas(root, width=w, height=h, highlightthickness=0, bd=0, cursor="crosshair", bg="black")
    cv.pack()
    img = tk.PhotoImage(data=base64.b64encode(png))
    cv.create_image(0, 0, image=img, anchor="nw")
    cv.create_rectangle(0, 0, w, h, fill="black", stipple="gray50", outline="", tags="dim")
    BAR = 34
    cv.create_rectangle(0, 0, w, BAR, fill="#1e1f22", outline="", tags="guide")
    guide = _GUIDE.get(_LANG, _GUIDE["ko"])["point" if mode == "point" else "region"]
    gf, gb = game_font()
    cv.create_text(w // 2, BAR // 2, text=guide, fill="#ffffff", font=(gf, 11, "bold") if gb else (gf, 11), tags="guide")
    state = {"x0": 0, "y0": 0, "bar_top": True}

    def on_bar(y):
        return y < BAR if state["bar_top"] else y > h - BAR

    def keep_bar_away(e):
        """안내 바가 마우스 자리를 가리지 않게 — 위쪽(채팅 버튼 등)으로 가면 아래로, 아래쪽으로 가면 위로 옮김"""
        if state["bar_top"] and e.y < BAR + 50:
            cv.move("guide", 0, h - BAR)
            state["bar_top"] = False
        elif not state["bar_top"] and e.y > h - BAR - 50:
            cv.move("guide", 0, -(h - BAR))
            state["bar_top"] = True
        cv.tag_raise("guide")

    if mode == "point":
        def motion(e):                       # 마우스를 따라다니는 십자선
            keep_bar_away(e)
            cv.delete("cross")
            cv.create_line(e.x, 0, e.x, h, fill="#e67e22", dash=(4, 3), tags="cross")
            cv.create_line(0, e.y, w, e.y, fill="#e67e22", dash=(4, 3), tags="cross")
            cv.create_oval(e.x - 6, e.y - 6, e.x + 6, e.y + 6, outline="#e67e22", width=2, tags="cross")
            cv.tag_raise("guide")

        def click(e):
            if on_bar(e.y):
                return                       # 안내 바 위는 무시
            result.clear()
            result["x"] = round(max(0, min(w, e.x)) / w, 4)
            result["y"] = round(max(0, min(h, e.y)) / h, 4)
            cv.delete("cross")
            cv.create_oval(e.x - 8, e.y - 8, e.x + 8, e.y + 8, fill="#e67e22", outline="#ffffff", width=2)
            root.after(250, root.destroy)    # 찍힌 위치를 잠깐 보여주고 닫음

        cv.bind("<Motion>", motion)
        cv.bind("<ButtonPress-1>", click)
        root.bind("<Escape>", lambda e: root.destroy())
        root.after(120000, root.destroy)
        _overlay_front(root)
        root.mainloop()
        return result

    def press(e):
        state["x0"], state["y0"] = e.x, e.y
        cv.delete("sel")

    def drag(e):
        keep_bar_away(e)
        cv.delete("sel")
        x0, y0 = state["x0"], state["y0"]
        cv.create_rectangle(x0, y0, e.x, e.y, outline="#e67e22", width=2, tags="sel")
        cv.create_text(min(x0, e.x) + 4, min(y0, e.y) - 10, anchor="w", fill="#e67e22", tags="sel",
                       text=f"{abs(e.x - x0)} × {abs(e.y - y0)}", font=("Consolas", 10, "bold"))

    def release(e):
        x0, y0 = state["x0"], state["y0"]
        if abs(e.x - x0) < 4 or abs(e.y - y0) < 4:
            return                           # 너무 작으면 다시 드래그
        x1, x2 = sorted((max(0, min(w, x0)), max(0, min(w, e.x))))
        y1, y2 = sorted((max(0, min(h, y0)), max(0, min(h, e.y))))
        result.clear()
        result["region"] = [round(x1 / w, 4), round(y1 / h, 4), round(x2 / w, 4), round(y2 / h, 4)]
        root.destroy()

    cv.bind("<Motion>", keep_bar_away)
    cv.bind("<ButtonPress-1>", press)
    cv.bind("<B1-Motion>", drag)
    cv.bind("<ButtonRelease-1>", release)
    root.bind("<Escape>", lambda e: root.destroy())
    root.after(120000, root.destroy)         # 2분 지나면 자동 취소
    _overlay_front(root)
    root.mainloop()
    return result


# ---------------------------------------------------------------- 안내 띠 (자동 보정 중 등)
# 리셋(Esc → R → Enter) 뒤로 캐릭터가 안 움직였는지 — 리셋하고 아무것도 안 했는데 또 리셋하면 건너뜀
# (게임에 리셋 쿨타임이 있어서 바로 다시 하면 '[Respawn]: You can reset after 4s' 로 씹히고 시간만 감)
# 리셋한 지 RESET_FRESH_SEC 초가 지나면 '방금 리셋함'으로 보지 않음 — 사용자가 손으로 걷거나 캐릭터가 죽는 건
# 앱이 모르기 때문에 (오래전 리셋을 믿고 건너뛰면 엉뚱한 자리에서 길을 걸음)
RESET_FRESH_SEC = 10.0
_RESET = {"at": 0.0}


def mark_reset():
    _RESET["at"] = time.time()


def mark_moved():
    _RESET["at"] = 0.0


def reset_fresh():
    at = _RESET["at"]
    return at > 0 and time.time() - at < RESET_FRESH_SEC


# 멈춘 기능도 리셋할지 (앱이 정함) — 레어 바이옴 팝핑 때문에 멈춘 경우는 열린 창(상점 등)을 닫으려고 리셋함
RESET_WHEN_STOPPED = [lambda: False]


def respawn(stop=None, *, startup=False):
    """Esc → R → Enter (0.5초 간격) → 방금 리셋하고 안 움직였으면 건너뜀 → 리셋했으면 True
    stop: 멈춤 신호 — 멈췄으면(매크로 끔 · 다른 서버 접속 등) · F7 을 누르고 있으면 · 로블록스 창을 앞으로 못 가져오면 키를 안 보냄
    (다른 창에 Esc · R · Enter 가 들어가지 않게)"""
    import time as _t

    def halted():
        if key_down_now("f7"):
            return True
        if stop is not None and stop.is_set():
            if startup:
                return True
            try:
                return not RESET_WHEN_STOPPED[0]()
            except Exception:
                return True
        return False
    if (not startup and reset_fresh()) or halted():
        return False
    hwnd = roblox_window_cached(1.0)
    if not hwnd:
        return False

    def wait(sec):
        if halted():
            raise InterruptedError
        _t.sleep(sec)
    try:
        return force_reset(hwnd, wait, halted=halted)
    except InterruptedError:
        return False


# ---------------------------------------------------------------- 강제 리셋 (화면으로 확인)
RESET_SAME = 1.5        # 두 화면의 평균 밝기 차이가 이보다 작으면 '안 바뀜' (Esc 메뉴가 열리고 닫히면 화면 대부분이 바뀌어서 훨씬 큼)
RESET_DIM = 0.8         # Esc 메뉴가 열리면 뒤 화면이 어두워짐 — 리셋 전 화면 밝기의 이 비율보다 어두우면 메뉴가 열린 것
RESET_TRIES = 3


def _screen_sig(hwnd):
    """로블록스 화면을 작게 (8칸마다 · 회색) → numpy 배열 또는 None (못 찍음)"""
    try:
        import numpy as np
        rect = client_rect(hwnd)
        if not rect or rect[2] < 50 or rect[3] < 50:
            return None
        data, w, h = grab(rect)
        px = np.frombuffer(data, np.uint8).reshape(h, w, 4)[::8, ::8, :3]
        return px.astype(np.float32).mean(axis=2)
    except Exception:
        return None


def _sig_diff(a, b):
    if a is None or b is None or a.shape != b.shape:
        return None
    return float(abs(a - b).mean())


def reset_judge(s0, s1, s3):
    """리셋 화면 판정 (테스트용으로 따로 뺌) — s0 리셋 전 · s1 Esc 뒤 · s3 Enter 뒤
    → "esc" (Esc 메뉴가 안 열림) · "stuck" (메뉴가 안 닫힘 = 재설정 안 됨) · "ok" (s3 이 없으면 Esc 단계만 봄)
    못 찍은 화면이 있으면 'ok' 로 봄 (예전처럼 확인 없이 진행)"""
    d01 = _sig_diff(s0, s1)
    if d01 is not None and d01 < RESET_SAME:
        return "esc"
    if s3 is None:
        return "ok"
    base = float(s0.mean()) if s0 is not None else 0.0
    dim1 = s1 is not None and base > 25 and float(s1.mean()) < base * RESET_DIM
    dim3 = base > 25 and float(s3.mean()) < base * RESET_DIM
    d13 = _sig_diff(s1, s3)
    if (d13 is not None and d13 < RESET_SAME) or (dim1 and dim3):
        return "stuck"
    return "ok"


def force_reset(hwnd, wait, halted=lambda: False, log=None):
    """강제 리셋 — Esc → R → Enter 를 키마다 로블록스 창을 맨 앞으로 가져와 누르고, 화면으로 됐는지 확인 (최대 RESET_TRIES 번)
      Esc 뒤 화면이 그대로 → 메뉴가 안 열림 (키가 다른 창 · 채팅창으로 감) → 처음부터 다시
      Enter 뒤에도 메뉴가 그대로 → 재설정이 안 됨 (R 이 안 들어감 등) → Esc 로 메뉴를 닫고 다시
    (예전엔 키만 보내고 '리셋함' 으로 기록해서, 리셋이 안 됐어도 다음 이동이 리셋을 건너뛰고 엉뚱한 자리에서 걸었음)
    wait(초): 기다림 (멈춤 확인 포함 · 멈추면 예외) · log(글, 색) → 리셋했으면 True"""
    def say(msg, c="y"):
        if log:
            log(msg, c)

    def front():
        if halted():
            raise InterruptedError
        if not is_foreground(hwnd):
            focus(hwnd, wait=0.15, click=True)
        return is_foreground(hwnd)

    for n in range(1, RESET_TRIES + 1):
        if not front():
            say(f"리셋: 로블록스 창을 맨 앞으로 못 가져옴 ({n}/{RESET_TRIES})")
            wait(1.0)
            continue
        s0 = _screen_sig(hwnd)
        key_tap("esc")
        wait(0.5)
        s1 = _screen_sig(hwnd)
        if reset_judge(s0, s1, None) == "esc":
            say(f"리셋: Esc 메뉴가 안 열림 — 다시 누름 ({n}/{RESET_TRIES})")
            wait(0.3)
            continue
        ok = True
        for k in ("r", "enter"):
            if not front():                       # 키 사이에 다른 창이 앞으로 옴 → 다시 가져와서 이어 누름
                ok = False
                break
            key_tap(k)
            wait(0.5)
        if not ok:
            say(f"리셋: 누르는 도중 로블록스 창이 뒤로 감 ({n}/{RESET_TRIES})")
            wait(1.0)
            continue
        s3 = _screen_sig(hwnd)
        if reset_judge(s0, s1, s3) == "stuck":
            say(f"리셋: 재설정이 안 됨 (메뉴가 그대로) — 메뉴를 닫고 다시 ({n}/{RESET_TRIES})")
            if front():
                key_tap("esc")
                wait(0.5)
                s = _screen_sig(hwnd)
                if s is not None and s0 is not None and float(s0.mean()) > 25 and float(s.mean()) < float(s0.mean()) * RESET_DIM:
                    key_tap("esc")                # 확인창 → 메뉴로만 돌아갔으면 한 번 더
                    wait(0.5)
            continue
        mark_reset()
        if n > 1:
            say(f"리셋 됨 ({n}번째)", "d")
        return True
    say(f"리셋을 {RESET_TRIES}번 해도 확인이 안 됨 — 그대로 진행 (로블록스 창을 한 번 눌러 주세요)", "n")
    return False


BANNER_TEXT = {
    "autocal": {
        "ko": "자동 보정 중 · 마우스와 키보드를 건드리지 마세요 (F7: 취소)",
        "en": "Auto calibrating · don't touch the mouse or keyboard (F7: cancel)",
        "ja": "自動補正中 · マウスとキーボードに触らないでください（F7: キャンセル）",
    },
    "sellcal": {
        "ko": "판매 자동 보정 · Captain Flarg 앞에서 E 를 누르세요 · 대화창이 뜨면 손을 떼세요 (F7: 취소)",
        "en": "Sell calibration · press E in front of Captain Flarg · hands off once the dialog opens (F7: cancel)",
        "ja": "販売の自動補正 · Captain Flarg の前で E を押してください · 会話が出たら手を離してください（F7: キャンセル）",
    },
    "merchcal": {
        "ko": "상인 자동 보정 · 상인 앞에서 E 를 누르세요 · 대화창이 뜨면 손을 떼세요 (F7: 취소)",
        "en": "Merchant calibration · press E in front of the merchant · hands off once the dialog opens (F7: cancel)",
        "ja": "商人の自動補正 · 商人の前で E を押してください · 会話が出たら手を離してください（F7: キャンセル）",
    },
    "craftcal": {
        "ko": "포션 제작 자동 보정 · Stella 앞에서 F 를 누르세요 · 제작 창이 뜨면 손을 떼세요 (F7: 취소)",
        "en": "Potion craft calibration · press F in front of Stella · hands off once the crafting window opens (F7: cancel)",
        "ja": "ポーション製作の自動補正 · Stella の前で F を押してください · 製作ウィンドウが出たら手を離してください（F7: キャンセル）",
    },
    "matchcal": {
        "ko": "메모리 매치 자동 보정 · 보드 앞에서 E 를 누르세요 · 창이 뜨면 손을 떼세요 (F7: 취소)",
        "en": "Memory match calibration · press E in front of the board · hands off once the window opens (F7: cancel)",
        "ja": "メモリーマッチの自動補正 · ボードの前で E を押してください · ウィンドウが出たら手を離してください（F7: キャンセル）",
    },
    "macro": {
        "ko": "매크로 작동 중 · 마우스와 키보드를 건드리지 마세요 (F3: 매크로 끄기)",
        "en": "Macro running · don't touch the mouse or keyboard (F3: turn the macro off)",
        "ja": "マクロ動作中 · マウスとキーボードに触らないでください（F3: マクロをオフ）",
    },
    "move": {
        "ko": "매크로 이동 중 · 마우스와 키보드를 건드리지 마세요 (F7: 정지)",
        "en": "Macro is moving · don't touch the mouse or keyboard (F7: stop)",
        "ja": "マクロ移動中 · マウスとキーボードに触らないでください（F7: 停止）",
    },
    "record": {
        "ko": "길 기록 중 · WASD · Space 로 걸어가고 도착하면 F6 · 화면은 돌리지 마세요 (F7: 취소)",
        "en": "Recording route · walk with WASD · Space and press F6 on arrival · don't turn the camera (F7: cancel)",
        "ja": "道を記録中 · WASD · Space で歩き、到着したらF6 · カメラは回さないでください（F7: キャンセル）",
    },
    "measure": {
        "ko": "시간 재는 중 · 도착하면 F6 · 그 밖엔 건드리지 마세요 (F7: 정지)",
        "en": "Timing · press F6 on arrival · don't touch anything else (F7: stop)",
        "ja": "時間計測中 · 到着したらF6 · それ以外は触らないでください（F7: 停止）",
    },
}


def _pid_alive(pid):
    if IS_WIN:
        h = ctypes.windll.kernel32.OpenProcess(0x100000, False, int(pid))     # SYNCHRONIZE
        if not h:
            return False
        try:
            return ctypes.windll.kernel32.WaitForSingleObject(h, 0) == 0x102    # WAIT_TIMEOUT = 아직 살아 있음
        finally:
            ctypes.windll.kernel32.CloseHandle(h)
    try:
        os.kill(int(pid), 0)
        return True
    except OSError:
        return False


def quiet_window(root, extra=0, capture=True):
    """안내 띠 · 상태 창처럼 위에만 떠 있는 창을 '포커스를 안 뺏는 창' 으로 만들고 띄움 → 창 핸들
    (전에는 창을 먼저 띄운 뒤 스타일을 바꿔서, 뜨는 순간 로블록스에서 포커스를 가져갔음 — 길 기록이 켜질 때 로블록스가 뒤로 밀림)
    1. 숨긴 채로 창을 만들고 스타일 (겹친 창 · 클릭 통과 · 포커스 안 가져감 · 작업 표시줄에 안 보임) 을 먼저 바꿈
    2. 띄우기 직전의 맨 앞 창을 기억 → 띄운 뒤 이 창이 맨 앞이 됐으면 그 창 (로블록스) 으로 바로 돌려 놓음
    capture=False: 화면 캡처에서 뺌 (매크로가 화면을 읽을 때 안 찍히게)"""
    root.withdraw()
    root.update_idletasks()
    hwnd = None
    if IS_WIN:
        try:
            hwnd = user32.GetAncestor(root.winfo_id(), 2) or root.winfo_id()
            ex = user32.GetWindowLongW(hwnd, -20)
            user32.SetWindowLongW(hwnd, -20, ex | 0x80000 | 0x20 | 0x8000000 | 0x80 | extra)
            if not capture:
                user32.SetWindowDisplayAffinity(hwnd, 0x11)
        except Exception:
            pass
    prev = user32.GetForegroundWindow() if IS_WIN else None
    root.deiconify()
    root.update()
    if IS_WIN and hwnd and prev and prev != hwnd:
        try:
            for _ in range(3):
                if user32.GetForegroundWindow() != hwnd:
                    break
                user32.SetForegroundWindow(prev)        # 방금 뜬 창이 포커스를 가져갔으면 돌려 놓음
                time.sleep(0.02)
        except Exception:
            pass
    return hwnd


def show_banner(kind="autocal", seconds=240, progress=None, parent=None):
    """화면 위 가운데에 안내 띠 — 클릭이 통과되고 포커스도 안 가져가서 로블록스 조작을 방해하지 않음
    (tkinter 라 별도 프로세스: macro.py --banner · 앱이 끝나면 끔 · 안 끄면 seconds 뒤 저절로 닫힘)
    게이지: 회색 띠가 왼쪽 → 오른쪽으로 파랗게 차오름 — progress 파일에 "목표(0~1) 걸리는 초" 를 쓰면
    지금 값에서 목표까지 그 시간 동안 고르게 차오름 (파일이 없으면 다 찬 파란 띠)
    parent: 앱 프로세스 번호 — 앱이 꺼지면 같이 닫힘 (오래 떠 있는 매크로 작동 띠)"""
    import tkinter as tk
    texts = BANNER_TEXT.get(kind, BANNER_TEXT["autocal"])
    text = texts.get(_LANG, texts["ko"])
    root = tk.Tk()
    root.overrideredirect(True)
    root.attributes("-topmost", True)
    try:
        root.attributes("-alpha", 0.92)
    except Exception:
        pass
    gf, gb = game_font()
    font = (gf, 12, "bold") if gb else (gf, 12)
    probe = tk.Label(root, text=text, font=font, padx=22, pady=10)
    w, h = probe.winfo_reqwidth(), probe.winfo_reqheight()
    probe.destroy()
    cv = tk.Canvas(root, width=w, height=h, highlightthickness=0, bd=0, bg="#4f545c")
    cv.pack()
    fill = cv.create_rectangle(0, 0, 0, h, width=0, fill="#5865f2")
    cv.create_text(w // 2, h // 2, text=text, fill="#ffffff", font=font)
    sw = root.winfo_screenwidth()
    rect = client_rect(roblox_window()) if IS_WIN else None
    cx, top = (rect[0] + rect[2] // 2, rect[1] + 8) if rect else (sw // 2, 8)
    root.geometry(f"{w}x{h}+{cx - w // 2}+{top}")
    quiet_window(root)                     # 포커스를 안 뺏고 띄움 (로블록스가 맨 앞에 그대로)
    st = {"cur": 1.0 if not progress else 0.0, "from": 0.0, "to": 1.0 if not progress else 0.0,
          "t0": 0.0, "dur": 0.0, "mtime": None}

    def tick():
        if progress:
            try:
                m = os.path.getmtime(progress)
                if m != st["mtime"]:
                    st["mtime"] = m
                    with open(progress, encoding="utf-8") as f:
                        to, dur = (float(v) for v in f.read().split()[:2])
                    st.update({"from": st["cur"], "to": min(1.0, max(0.0, to)), "t0": time.time(), "dur": max(0.0, dur)})
            except (OSError, ValueError):
                pass
            k = 1.0 if st["dur"] <= 0 else min(1.0, (time.time() - st["t0"]) / st["dur"])
            st["cur"] = st["from"] + (st["to"] - st["from"]) * k
        cv.coords(fill, 0, 0, int(w * st["cur"]), h)
        st["n"] = st.get("n", 0) + 1
        if parent and st["n"] % 20 == 0 and not _pid_alive(parent):
            root.destroy()
            return
        root.after(50, tick)
    tick()
    root.after(int(seconds * 1000), root.destroy)
    root.mainloop()


# ---------------------------------------------------------------- 현재 행동 (로블록스 화면 위 가운데)
def show_status(path, parent=None):
    """로블록스 화면 위 가운데에 뜨는 현재 행동 (+ 안전 모드 안내) · overlay.py
    (tkinter 라 별도 프로세스: macro.py --status 파일 · 앱이 파일에 줄들을 씀 · 앱이 꺼지면 같이 닫힘)
    윈도우에서 겹친 창(픽셀마다 투명도)을 못 만들면 단순한 창으로"""
    if IS_WIN:
        try:
            import overlay
            gf, gb = game_font()
            overlay.run(path, parent, _LANG, gf, bold=gb,
                        rect_fn=lambda: client_rect(roblox_window_cached(2.0)), alive_fn=_pid_alive)
            return
        except Exception:
            pass
    _show_status_simple(path, parent)


def _show_status_simple(path, parent=None):
    """단순한 상태 창 (가운데 정렬 "라벨 값" 줄 · 창 전체 투명도 · 화면 위 가운데) — 겹친 창을 못 쓸 때"""
    import json as _json
    import tkinter as tk
    import overlay
    labels = overlay._labels(_LANG)
    BG, LINE = "#121216", "#2a2d35"
    family = game_font()[0]
    root = tk.Tk()
    root.overrideredirect(True)
    root.attributes("-topmost", True)
    try:
        root.attributes("-alpha", 0.85)
    except Exception:
        pass
    root.configure(bg=BG)
    box = tk.Frame(root, bg=BG, padx=20, pady=16)
    box.pack(fill="both", expand=True)
    st = {"mtime": None, "rows": None, "n": 0, "shown": False, "geo": None}

    def build(rows):
        for w in box.winfo_children():
            w.destroy()
        for r in rows:
            kind = r[0]
            if kind == "div":
                tk.Frame(box, bg=LINE, height=1).pack(fill="x", pady=4)
                continue
            size, extra, vcol = overlay.STYLE.get(kind, overlay.STYLE["line"])
            f = (family, max(7, int(size * 0.5)))
            line = tk.Frame(box, bg=BG)
            line.pack(anchor="center", pady=(extra // 2, 0))
            col = r[3] if len(r) > 3 and r[3] else vcol
            if r[2] not in (None, ""):
                tk.Label(line, text=overlay._value(r[2], _LANG), bg=BG, fg=col, font=f, wraplength=480, justify="center").pack(side="right")
            tk.Label(line, text=labels.get(r[1], r[1]), bg=BG, fg=overlay.LABEL, font=f).pack(side="right")

    def place():
        root.update_idletasks()
        w, h = root.winfo_reqwidth(), root.winfo_reqheight()
        rect = client_rect(roblox_window_cached(2.0)) if IS_WIN else None
        if rect and rect[2] > 200:
            x, y = rect[0] + (rect[2] - w) // 2, rect[1] + int(overlay.TOP * max(overlay.SCALE_MIN, min(overlay.SCALE_MAX, min(rect[2] / 1920, rect[3] / 1080))))
        else:
            x, y = (root.winfo_screenwidth() - w) // 2, overlay.TOP
        geo = f"{w}x{h}+{x}+{y}"
        if geo != st["geo"]:
            st["geo"] = geo
            root.geometry(geo)

    def tick():
        try:
            m = os.path.getmtime(path)
            if m != st["mtime"]:
                st["mtime"] = m
                with open(path, encoding="utf-8") as f:
                    d = _json.load(f)
                if not d.get("on", True):
                    root.destroy()
                    return
                rows = [list(x) for x in d.get("rows") or [] if isinstance(x, list) and len(x) >= 3]
                if rows != st["rows"]:
                    st["rows"] = rows
                    build(rows)
                if not st["shown"]:
                    st["shown"] = True
                    quiet_window(root, capture=False)
        except (OSError, ValueError):
            pass
        st["n"] += 1
        if st["n"] % 2 == 0:
            place()
        if parent and st["n"] % 10 == 0 and not _pid_alive(parent):
            root.destroy()
            return
        root.after(250, tick)

    root.withdraw()
    tick()
    root.mainloop()


# ---------------------------------------------------------------- 화면 캡처 / OCR
class ScreenGrabber:
    """with ScreenGrabber() as g: g.grab({"left", "top", "width", "height"}) → .bgra / .width / .height (mss 와 같은 모양)
    자주 찍는 곳(자동 낚시)용 — mss 는 BitBlt 에 CAPTUREBLT 를 붙여서 찍는데, 이러면 윈도우가 매번 모든 창을 다시 합쳐서
    자주 찍을수록 게임이 버벅이고 커서가 깜빡임 → CAPTUREBLT 없이 SRCCOPY 로만 찍음 (DC · 비트맵은 재사용)
    윈도우가 아니거나 실패하면 mss 로 찍음"""

    class _Shot:
        __slots__ = ("bgra", "width", "height")

        def __init__(self, bgra, width, height):
            self.bgra, self.width, self.height = bgra, width, height

    def __init__(self):
        self._mss = None
        self._src = self._mem = self._old = None
        self._bmps = {}                       # (w, h) → (비트맵, 픽셀 주소)

    def __enter__(self):
        if IS_WIN:
            try:
                self._api()
                self._src = self._u.GetDC(None)
                self._mem = self._g.CreateCompatibleDC(self._src)
                if not self._src or not self._mem:
                    raise OSError("GetDC")
            except Exception:
                self._close_gdi()
        if not self._mem:
            import mss
            self._mss = mss.mss()
        return self

    def __exit__(self, *exc):
        self._close_gdi()
        if self._mss:
            self._mss.close()
            self._mss = None
        return False

    def _api(self):
        # 다른 곳의 user32/gdi32 설정과 섞이지 않게 따로 불러서 64비트 핸들 타입을 지정
        from ctypes import wintypes as W
        u, g = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
        u.GetDC.argtypes, u.GetDC.restype = [W.HWND], W.HDC
        u.ReleaseDC.argtypes, u.ReleaseDC.restype = [W.HWND, W.HDC], ctypes.c_int
        g.CreateCompatibleDC.argtypes, g.CreateCompatibleDC.restype = [W.HDC], W.HDC
        g.DeleteDC.argtypes, g.DeleteDC.restype = [W.HDC], W.BOOL
        g.SelectObject.argtypes, g.SelectObject.restype = [W.HDC, W.HGDIOBJ], W.HGDIOBJ
        g.DeleteObject.argtypes, g.DeleteObject.restype = [W.HGDIOBJ], W.BOOL
        g.CreateDIBSection.argtypes = [W.HDC, ctypes.c_void_p, W.UINT, ctypes.POINTER(ctypes.c_void_p), W.HANDLE, W.DWORD]
        g.CreateDIBSection.restype = W.HBITMAP
        g.BitBlt.argtypes = [W.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, W.HDC, ctypes.c_int, ctypes.c_int, W.DWORD]
        g.BitBlt.restype = W.BOOL
        g.GdiFlush.argtypes, g.GdiFlush.restype = [], W.BOOL
        self._u, self._g = u, g

    def _bitmap(self, w, h):
        hit = self._bmps.get((w, h))
        if hit:
            return hit
        from ctypes import wintypes as W

        class BIH(ctypes.Structure):
            _fields_ = [("biSize", W.DWORD), ("biWidth", W.LONG), ("biHeight", W.LONG), ("biPlanes", W.WORD),
                        ("biBitCount", W.WORD), ("biCompression", W.DWORD), ("biSizeImage", W.DWORD),
                        ("biXPelsPerMeter", W.LONG), ("biYPelsPerMeter", W.LONG), ("biClrUsed", W.DWORD),
                        ("biClrImportant", W.DWORD)]

        class BI(ctypes.Structure):
            _fields_ = [("bmiHeader", BIH), ("bmiColors", W.DWORD * 3)]

        bi = BI()
        bi.bmiHeader.biSize = ctypes.sizeof(BIH)
        bi.bmiHeader.biWidth, bi.bmiHeader.biHeight = w, -h      # 음수 = 위에서 아래로 (mss 와 같은 줄 순서)
        bi.bmiHeader.biPlanes, bi.bmiHeader.biBitCount = 1, 32    # BGRA
        bits = ctypes.c_void_p()
        bmp = self._g.CreateDIBSection(self._mem, ctypes.byref(bi), 0, ctypes.byref(bits), None, 0)
        if not bmp or not bits.value:
            raise OSError("CreateDIBSection")
        if len(self._bmps) >= 8:                  # 크기가 자꾸 바뀌면 오래된 것부터 정리
            self._free_bitmaps()
        self._bmps[(w, h)] = (bmp, bits.value)
        return bmp, bits.value

    def grab(self, box):
        x, y = int(box["left"]), int(box["top"])
        w, h = max(1, int(box["width"])), max(1, int(box["height"]))
        if self._mss:
            img = self._mss.grab({"left": x, "top": y, "width": w, "height": h})
            return self._Shot(bytes(img.bgra), img.width, img.height)
        try:
            bmp, bits = self._bitmap(w, h)
            old = self._g.SelectObject(self._mem, bmp)
            if self._old is None:
                self._old = old                   # 처음 DC 에 있던 비트맵 (닫을 때 되돌림)
            if not self._g.BitBlt(self._mem, 0, 0, w, h, self._src, x, y, 0x00CC0020):   # SRCCOPY (CAPTUREBLT 없음)
                raise OSError("BitBlt")
            self._g.GdiFlush()
            return self._Shot(ctypes.string_at(bits, w * h * 4), w, h)
        except Exception:
            # 잠금 화면 · 관리자 권한 창 등으로 실패하면 이번 실행 동안은 mss 로
            self._close_gdi()
            import mss
            self._mss = mss.mss()
            return self.grab(box)

    def _free_bitmaps(self):
        if self._mem and self._old is not None:
            self._g.SelectObject(self._mem, self._old)
        for bmp, _ in self._bmps.values():
            self._g.DeleteObject(bmp)
        self._bmps.clear()

    def _close_gdi(self):
        try:
            if self._mem:
                self._free_bitmaps()
                self._g.DeleteDC(self._mem)
            if self._src:
                self._u.ReleaseDC(None, self._src)
        except Exception:
            pass
        self._src = self._mem = self._old = None


def grab(region):
    """region = (left, top, width, height) 화면 좌표 → (bgra bytes, width, height)"""
    import mss
    with mss.mss() as s:
        img = s.grab({"left": int(region[0]), "top": int(region[1]),
                      "width": max(1, int(region[2])), "height": max(1, int(region[3]))})
        return bytes(img.bgra), img.width, img.height


def _upscale_bgra(data, w, h, k):
    """작은 글씨 인식률을 위해 k배 확대 (최근접)"""
    if k <= 1:
        return data, w, h
    src = memoryview(data)
    rows = []
    for y in range(h):
        row = src[y * w * 4:(y + 1) * w * 4]
        big = b"".join(bytes(row[x * 4:x * 4 + 4]) * k for x in range(w))
        rows.append(big * k)
    return b"".join(rows), w * k, h * k


def _downscale_bgra(data, w, h, k):
    """너무 큰 영역은 1/k 로 축소 (윈도우 OCR 최대 크기 제한)"""
    src = memoryview(data)
    nw, nh = max(1, w // k), max(1, h // k)
    rows = []
    for y in range(nh):
        sy = y * k * w * 4
        rows.append(b"".join(bytes(src[sy + x * k * 4: sy + x * k * 4 + 4]) for x in range(nw)))
    return b"".join(rows), nw, nh


OCR_TIMEOUT = 12.0


def _ocr_worker(data, w, h):
    """윈도우 내장 OCR. asyncio 대신 작업 상태를 직접 확인 (스레드에서 멈추는 문제 방지)"""
    from winrt.windows.media.ocr import OcrEngine
    from winrt.windows.graphics.imaging import SoftwareBitmap, BitmapPixelFormat
    from winrt.windows.storage.streams import DataWriter

    if w * h < 200 * 60:                     # 작은 영역은 확대해서 읽기
        data, w, h = _upscale_bgra(data, w, h, 2)
    try:
        limit = int(OcrEngine.max_image_dimension)
    except Exception:
        limit = 2600
    k = 1
    while max(w, h) // k > limit:
        k += 1
    if k > 1:
        data, w, h = _downscale_bgra(data, w, h, k)

    engine = OcrEngine.try_create_from_user_profile_languages()
    if engine is None:
        raise RuntimeError("윈도우 OCR 언어 없음 (윈도우 설정 → 언어에서 한국어/영어 언어팩 설치 필요)")
    dw = DataWriter()
    dw.write_bytes(data)
    bmp = SoftwareBitmap.create_copy_from_buffer(dw.detach_buffer(), BitmapPixelFormat.BGRA8, w, h)
    op = engine.recognize_async(bmp)

    if hasattr(op, "status") and hasattr(op, "get_results"):
        end = time.time() + OCR_TIMEOUT
        while int(op.status) == 0:           # 0 = Started (진행 중)
            if time.time() > end:
                try:
                    op.cancel()
                except Exception:
                    pass
                raise TimeoutError("OCR 시간 초과")
            time.sleep(0.02)
        st = int(op.status)
        if st != 1:                          # 1 = Completed
            code = getattr(op, "error_code", None)
            raise RuntimeError(f"OCR 실패 (상태 {st}{', ' + str(code) if code is not None else ''})")
        return op.get_results().text

    # 예전 winrt 버전: await 방식
    import asyncio

    async def wait_op():
        return await op
    return asyncio.run(asyncio.wait_for(wait_op(), OCR_TIMEOUT)).text


# ---- RapidOCR (PaddleOCR 모델을 onnxruntime 으로 실행) — 윈도우 OCR 보다 훨씬 정확, 게임 글자(테두리·배경색)에 강함
# 앱 안에서 바로 돌리지 않고 따로 띄운 일꾼 프로세스(ocr_proc.py)에서 돌림:
#  · OCR 라이브러리 · 모델이 앱 메모리에 올라가지 않음 (전체 화면을 한 번 읽으면 수백 MB 로 늘고 안 줄었음)
#  · 일꾼은 한동안 안 쓰면 스스로 꺼짐 → 메모리를 전부 돌려받음 · 필요할 때 다시 뜸 (처음 1~2초)
#  · 코어를 다 쓰지 않고 낮은 우선순위로 돌아서 게임이 덜 버벅임
#  · 응답이 없으면 일꾼째로 끄면 되므로 멈춘 OCR 스레드가 쌓이지 않음
class _OcrProc:
    START_TIMEOUT = 90.0                       # 모델을 처음 불러오는 시간 (느린 PC)

    def __init__(self):
        self.p = None
        self.lock = threading.Lock()
        self.failed = None                     # 일꾼을 못 띄운 이유 (그 뒤로는 윈도우 OCR)

    def __bool__(self):
        return True

    def alive(self):
        return self.p is not None and self.p.poll() is None

    def _kill(self):
        p, self.p = self.p, None
        if p is not None:
            try:
                p.kill()
            except Exception:
                pass

    @staticmethod
    def _read_msg(p, timeout):
        import json
        import queue
        import struct
        q = queue.Queue()

        def rd():
            try:
                f = p.stdout
                n = f.read(4)
                if len(n) < 4:
                    q.put(EOFError("OCR 일꾼이 끝남"))
                    return
                body = f.read(struct.unpack("<I", n)[0])
                q.put(json.loads(body.decode("utf-8")))
            except Exception as e:
                q.put(e)
        threading.Thread(target=rd, daemon=True).start()
        try:
            r = q.get(timeout=timeout)
        except queue.Empty:
            raise TimeoutError("OCR 응답 없음 (시간 초과)")
        if isinstance(r, Exception):
            raise r
        return r

    def _spawn(self):
        import subprocess
        script = Path(__file__).resolve().parent / "ocr_proc.py"
        flags = (0x08000000 | 0x00004000) if IS_WIN else 0     # 창 없이 · 보통보다 낮은 우선순위
        self.p = subprocess.Popen([sys.executable, str(script)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, creationflags=flags)
        try:
            msg = self._read_msg(self.p, self.START_TIMEOUT)
        except Exception as e:
            self._kill()
            raise RuntimeError(f"OCR 일꾼을 못 띄움: {e}")
        if msg.get("error") or not msg.get("ready"):
            self._kill()
            self.failed = msg.get("error") or "OCR 일꾼이 준비되지 않음"
            raise RuntimeError(self.failed)

    def call(self, op, data, w, h, timeout=None):
        import json
        import struct
        head = json.dumps({"op": op, "w": int(w), "h": int(h)}).encode("utf-8")
        req = struct.pack("<I", len(head)) + head + bytes(data)
        with self.lock:
            for attempt in (1, 2):
                if not self.alive():
                    self._spawn()
                try:
                    self.p.stdin.write(req)
                    self.p.stdin.flush()
                    r = self._read_msg(self.p, timeout or OCR_TIMEOUT)
                    break
                except TimeoutError:
                    self._kill()                 # 멈춘 일꾼은 끄고 (다음에 새로 띄움)
                    raise
                except (OSError, EOFError, ValueError):
                    self._kill()                 # 쉬다가 막 꺼진 일꾼 → 새로 띄워서 한 번 더
                    if attempt == 2:
                        raise RuntimeError("OCR 일꾼 응답 없음")
        if r.get("error"):
            raise RuntimeError(r["error"])
        return r.get("result")

    def close(self):
        with self.lock:
            self._kill()


_OCR = _OcrProc()
_RAPID_OK = []


def rapid_available():
    """RapidOCR 가 설치돼 있고 일꾼을 띄울 수 있는지 (라이브러리를 불러오지 않고 있는지만 봄)"""
    if _OCR.failed:
        return False
    if not _RAPID_OK:
        import importlib.util
        try:
            _RAPID_OK.append(importlib.util.find_spec("rapidocr_onnxruntime") is not None
                             and importlib.util.find_spec("onnxruntime") is not None)
        except Exception:
            _RAPID_OK.append(False)
    return _RAPID_OK[0]


# OCR 감지 방식 (Acrux 설정): auto = RapidOCR 가 있으면 RapidOCR, 없으면 윈도우 OCR / rapid / windows
OCR_MODE = {"mode": "auto"}


def set_ocr_mode(mode):
    OCR_MODE["mode"] = mode if mode in ("auto", "rapid", "windows") else "auto"


def ocr_engine():
    """지금 쓸 RapidOCR 일꾼 (윈도우 OCR 을 쓸 거면 None) — RapidOCR 를 골랐어도 설치가 안 돼 있으면 윈도우 OCR"""
    if OCR_MODE["mode"] == "windows" or not rapid_available():
        return None
    return _OCR


def ocr_engine_name():
    return "RapidOCR" if ocr_engine() else "윈도우 OCR"


def _rapid(op, data, w, h):
    """RapidOCR 일꾼으로 읽기 · 일꾼을 못 띄우면 None (그때는 윈도우 OCR 로)"""
    eng = ocr_engine()
    if eng is None:
        return None
    try:
        return eng.call(op, data, w, h)
    except RuntimeError:
        if _OCR.failed:                        # 설치가 깨져서 못 띄움 → 이번부터 윈도우 OCR
            return None
        raise


def ocr_item_bgra(data, w, h):
    """아이템 칸 읽기: 이름 + 개수. 전체를 읽고, 개수를 못 찾으면 오른쪽 아래만 따로 다시 읽음"""
    import re
    text = ocr_bgra(data, w, h)
    if ocr_engine() is not None and not re.search(r"[x×X]\s*[0-9]", text or ""):
        try:
            cnt = _rapid("count", data, w, h)
        except Exception:
            cnt = None
        if cnt:
            # 전체 읽기에서 섞여 들어온 깨진 개수 조각은 빼고 붙임
            lines = [ln for ln in (text or "").splitlines() if not re.fullmatch(r"\s*[x×X]\S*\s*", ln)]
            text = "\n".join(lines + [cnt])
    return text


_OCR_STUCK = []         # 시간 초과로 버려졌지만 아직 안 끝난 OCR 스레드
OCR_STUCK_MAX = 3
_OCR_LOCK = threading.Lock()


def _run_ocr(fn):
    """OCR 을 별도 스레드에서 실행 → 결과 (OCR_TIMEOUT 안에 안 끝나면 TimeoutError)
    시간 초과된 OCR 이 OCR_STUCK_MAX 개 넘게 아직 안 끝났으면 새로 띄우지 않고 바로 실패 → 멈춘 OCR 스레드가 계속 쌓이지 않음"""
    with _OCR_LOCK:
        _OCR_STUCK[:] = [t for t in _OCR_STUCK if t.is_alive()]
        if len(_OCR_STUCK) >= OCR_STUCK_MAX:
            raise TimeoutError("OCR 응답 없음 (앞의 OCR 이 아직 안 끝남)")
    box = {}

    def run():
        try:
            box["v"] = fn()
        except BaseException as e:
            box["err"] = e
    t = threading.Thread(target=run, daemon=True)
    t.start()
    t.join(OCR_TIMEOUT + 3)
    if t.is_alive():
        with _OCR_LOCK:
            _OCR_STUCK.append(t)
        raise TimeoutError("OCR 응답 없음 (시간 초과)")
    if "err" in box:
        raise box["err"]
    return box.get("v")


def ocr_bgra(data, w, h):
    """별도 스레드에서 OCR 실행. 어떤 경우에도 OCR_TIMEOUT 안에 결과 또는 오류를 돌려줌
    RapidOCR 가 설치돼 있으면 그걸로, 아니면 윈도우 내장 OCR"""
    if ocr_engine() is not None:
        text = _rapid("text", data, w, h)     # 일꾼이 시간 초과를 알아서 처리 (멈추면 일꾼째로 끔)
        if text is not None:
            return text or ""
    return _run_ocr(lambda: _ocr_worker(data, w, h)) or ""


def _win_boxes(data, w, h):
    """윈도우 OCR → [(글자 줄, x1, y1, x2, y2)] (받은 이미지 픽셀 기준)"""
    from winrt.windows.media.ocr import OcrEngine
    from winrt.windows.graphics.imaging import SoftwareBitmap, BitmapPixelFormat
    from winrt.windows.storage.streams import DataWriter
    k_up = 1
    if w * h < 200 * 60:
        data, w, h = _upscale_bgra(data, w, h, 2)
        k_up = 2
    try:
        limit = int(OcrEngine.max_image_dimension)
    except Exception:
        limit = 2600
    k = 1
    while max(w, h) // k > limit:
        k += 1
    if k > 1:
        data, w, h = _downscale_bgra(data, w, h, k)
    scale = k / k_up                         # 읽은 이미지 → 원래 이미지 배율
    engine = OcrEngine.try_create_from_user_profile_languages()
    if engine is None:
        raise RuntimeError("윈도우 OCR 언어 없음")
    dw = DataWriter()
    dw.write_bytes(data)
    bmp = SoftwareBitmap.create_copy_from_buffer(dw.detach_buffer(), BitmapPixelFormat.BGRA8, w, h)
    op = engine.recognize_async(bmp)
    end = time.time() + OCR_TIMEOUT
    while int(op.status) == 0:
        if time.time() > end:
            raise TimeoutError("OCR 시간 초과")
        time.sleep(0.02)
    if int(op.status) != 1:
        raise RuntimeError("OCR 실패")
    out = []
    for line in op.get_results().lines:
        rs = [wd.bounding_rect for wd in line.words]
        if not rs:
            continue
        x1, y1 = min(r.x for r in rs), min(r.y for r in rs)
        x2, y2 = max(r.x + r.width for r in rs), max(r.y + r.height for r in rs)
        out.append((line.text, x1 * scale, y1 * scale, x2 * scale, y2 * scale))
    return out


def ocr_boxes(region_ratio=None):
    """로블록스 창(또는 그 안의 비율 영역)의 글자 덩어리와 위치 → [(글자, 가운데 x, 가운데 y, 너비, 높이)] — 위치는 창 기준 비율
    자동 보정에서 버튼 · 창을 글자로 찾을 때 씀"""
    hwnd = roblox_window()
    rect = client_rect(hwnd) if hwnd else None
    if not rect:
        raise RuntimeError("로블록스 창을 찾을 수 없음")
    r = region_ratio or [0, 0, 1, 1]
    x1, y1 = to_screen(min(r[0], r[2]), min(r[1], r[3]), rect)
    x2, y2 = to_screen(max(r[0], r[2]), max(r[1], r[3]), rect)
    data, w, h = grab((x1, y1, x2 - x1, y2 - y1))

    found = _rapid("boxes", data, w, h) if ocr_engine() is not None else None
    if found is None:
        found = _run_ocr(lambda: _win_boxes(data, w, h))
    out = []
    for text, a, b, c, d in found or []:
        cx, cy = to_ratio(x1 + (a + c) / 2, y1 + (b + d) / 2, rect)
        out.append((str(text), cx, cy, (c - a) / max(1, rect[2]), (d - b) / max(1, rect[3])))
    return out


def ocr_region(region_ratio, item=False, bring_front=True):
    """로블록스 창 기준 비율 영역 [x1, y1, x2, y2] 을 읽음 (먼저 로블록스 창을 맨 앞으로)
    item=True: 아이템 칸(이름 + 오른쪽 아래 개수)으로 읽기 · bring_front=False: 이미 앞에 있을 때 (0.25초 아낌)"""
    hwnd = roblox_window_cached(1.0) if not bring_front else roblox_window()
    if bring_front:
        focus(hwnd, wait=0.25)
    rect = client_rect(hwnd)
    if not rect:
        raise RuntimeError("로블록스 창을 찾을 수 없음")
    x1, y1 = to_screen(min(region_ratio[0], region_ratio[2]), min(region_ratio[1], region_ratio[3]), rect)
    x2, y2 = to_screen(max(region_ratio[0], region_ratio[2]), max(region_ratio[1], region_ratio[3]), rect)
    data, w, h = grab((x1, y1, x2 - x1, y2 - y1))
    return ocr_item_bgra(data, w, h) if item else ocr_bgra(data, w, h)


# ---------------------------------------------------------------- 게임 알림 감지 (오른쪽에 뜨는 알림 카드 등)
NOTICE_COLORS = {
    # 알림 제목 색 — red: "Cannot Fish" 같은 빨간 알림 (제목 · 꺾쇠가 빨강)
    "red": lambda r, g, b: (r > 170) & (r - g > 90) & (r - b > 70),
    # blue: "Auto Crafted" 같은 하늘색 알림 (제목 · 글자가 하늘색)
    "blue": lambda r, g, b: (b > 200) & (b - r > 60) & (g > 130),
}


def notice_check(sct, rect, region, keywords, color="red", min_ratio=0.004):
    """알림 영역(로블록스 창 비율 [x1, y1, x2, y2])에 keywords 중 하나가 쓰인 알림이 떠 있는지 → 읽은 글자 또는 None
    1) 그 색(예: 빨간 제목) 칸이 영역의 min_ratio 이상인지 먼저 봄 (가벼움) → 2) 있으면 그때만 OCR 로 글자 확인
    (빨간 바닥 같은 배경을 알림으로 착각하지 않게) · OCR 을 못 쓰면 색만으로 판단"""
    import numpy as np
    x1, y1 = to_screen(min(region[0], region[2]), min(region[1], region[3]), rect)
    x2, y2 = to_screen(max(region[0], region[2]), max(region[1], region[3]), rect)
    w, h = max(1, x2 - x1), max(1, y2 - y1)
    img = sct.grab({"left": x1, "top": y1, "width": w, "height": h})
    data = bytes(img.bgra)
    px = np.frombuffer(data, np.uint8).reshape(img.height, img.width, 4).astype(np.int16)
    b, g, r = px[..., 0], px[..., 1], px[..., 2]
    hit = NOTICE_COLORS[color](r, g, b)
    if hit.mean() < min_ratio:
        return None
    try:
        text = ocr_bgra(data, img.width, img.height)
    except Exception:
        return "(OCR 없음 · 색으로 판단)"
    low = " ".join(str(text).lower().split())
    return text if any(k in low for k in keywords) else None


def wait_for_roblox(timeout=90.0, stop=None):
    """로블록스 창이 뜰 때까지 기다림"""
    end = time.time() + timeout
    while time.time() < end:
        if stop and stop.is_set():
            return None
        h = roblox_window()
        if h:
            return h
        time.sleep(0.5)
    return None


def pick_region_to_file(path, mode="region"):
    """결과를 파일로 저장 (창 없는 실행/exe 에선 표준 출력이 없어서 파일로 주고받음)"""
    import json as _json
    global _SHOWN_PATH
    _SHOWN_PATH = str(path) + ".shown"
    try:
        res = pick_region_overlay(mode)
    except Exception as e:
        res = {"error": str(e)}
    Path(path).write_text(_json.dumps(res, ensure_ascii=False), encoding="utf-8")


MOD_PICK = {"ko": ("Acrux 모드 파일 고르기", "Acrux 모드"), "en": ("Choose an Acrux mod file", "Acrux mod"),
            "ja": ("Acrux モッドファイルを選択", "Acrux モッド")}


def pick_file_to_file(path, kind="program"):
    """프로그램 고르기 창 (tkinter) — 고른 경로를 파일로 저장 · kind="mod": 모드 파일 (.acxm · 예전 .acrux · .zip)"""
    import json as _json
    res = {"error": "취소됨"}
    try:
        import tkinter as tk
        from tkinter import filedialog
        root = tk.Tk()
        root.withdraw()
        root.attributes("-topmost", True)
        g = _GUIDE.get(_LANG, _GUIDE["ko"])
        if kind == "mod":
            t, n = MOD_PICK.get(_LANG, MOD_PICK["ko"])
            p = filedialog.askopenfilename(title=t, parent=root, filetypes=[(n, "*.acxm *.acrux *.zip"), (g["all"], "*.*")])
        else:
            p = filedialog.askopenfilename(title=g["file"], parent=root,
                                           filetypes=[(g["prog"], "*.exe *.lnk *.bat *.cmd *.ahk *.py *.pyw"), (g["all"], "*.*")])
        root.destroy()
        if p:
            res = {"path": str(Path(p))}
    except Exception as e:
        res = {"error": str(e)}
    Path(path).write_text(_json.dumps(res, ensure_ascii=False), encoding="utf-8")


if __name__ == "__main__" and "--pick-file" in sys.argv:
    pick_file_to_file(sys.argv[sys.argv.index("--pick-file") + 1])
elif __name__ == "__main__" and "--pick-mod" in sys.argv:
    pick_file_to_file(sys.argv[sys.argv.index("--pick-mod") + 1], "mod")
elif __name__ == "__main__" and "--pick-region" in sys.argv:
    pick_region_to_file(sys.argv[sys.argv.index("--pick-region") + 1])
elif __name__ == "__main__" and "--pick-point" in sys.argv:
    pick_region_to_file(sys.argv[sys.argv.index("--pick-point") + 1], "point")
elif __name__ == "__main__" and "--status" in sys.argv:
    _pp = sys.argv[sys.argv.index("--parent") + 1] if "--parent" in sys.argv[:-1] else None
    show_status(sys.argv[sys.argv.index("--status") + 1], parent=_pp)
elif __name__ == "__main__" and "--banner" in sys.argv:
    _i = sys.argv.index("--banner")
    _p = sys.argv[sys.argv.index("--progress") + 1] if "--progress" in sys.argv[:-1] else None
    _pp = sys.argv[sys.argv.index("--parent") + 1] if "--parent" in sys.argv[:-1] else None
    show_banner(sys.argv[_i + 1] if len(sys.argv) > _i + 1 else "autocal", progress=_p, parent=_pp,
                seconds=86400 if _pp else 240)
