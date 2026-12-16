import sys
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import macro

GAME = np.full((60, 100), 120.0, np.float32)
MENU = np.full((60, 100), 50.0, np.float32)          # Esc 메뉴 — 뒤 화면이 어두워짐


class Judge(unittest.TestCase):
    def test_esc_not_opened(self):
        self.assertEqual(macro.reset_judge(GAME, GAME + 0.5, None), "esc")

    def test_menu_stuck(self):
        self.assertEqual(macro.reset_judge(GAME, MENU, MENU + 3), "stuck")

    def test_reset_ok(self):
        self.assertEqual(macro.reset_judge(GAME, MENU, GAME + 10), "ok")

    def test_no_screen_is_ok(self):
        self.assertEqual(macro.reset_judge(None, None, None), "ok")


class Game:
    """로블록스 흉내: 앞에 있을 때만 키가 들어감 · 처음 tries_lost 번은 Esc 가 안 들어감"""
    def __init__(self, esc_lost=0, r_lost=0):
        self.menu = False
        self.resets = 0
        self.esc_lost, self.r_lost = esc_lost, r_lost
        self.keys = []

    def tap(self, k):
        self.keys.append(k)
        if k == "esc":
            if self.esc_lost:
                self.esc_lost -= 1
                return
            self.menu = not self.menu
        elif k == "r" and self.menu:
            if self.r_lost:
                self.r_lost -= 1
                return
            self.resets += 1
            self.menu = False

    def sig(self, hwnd):
        return (MENU if self.menu else GAME).copy()


def run(g):
    logs = []
    with patch.object(macro, "key_tap", g.tap), patch.object(macro, "_screen_sig", g.sig), \
         patch.object(macro, "is_foreground", lambda h: True), patch.object(macro, "focus", lambda *a, **k: False):
        ok = macro.force_reset(1, lambda s: None, log=lambda m, c: logs.append(m))
    return ok, logs


class Force(unittest.TestCase):
    def test_normal(self):
        g = Game()
        ok, logs = run(g)
        self.assertTrue(ok)
        self.assertEqual(g.resets, 1)
        self.assertEqual(g.keys, ["esc", "r", "enter"])

    def test_esc_lost_then_retry(self):
        g = Game(esc_lost=1)
        ok, logs = run(g)
        self.assertTrue(ok)
        self.assertEqual(g.resets, 1)
        self.assertFalse(g.menu)

    def test_r_lost_closes_menu_and_retries(self):
        g = Game(r_lost=1)
        ok, logs = run(g)
        self.assertTrue(ok)
        self.assertEqual(g.resets, 1)
        self.assertFalse(g.menu)

    def test_gives_up_with_menu_closed(self):
        g = Game(r_lost=9)
        ok, logs = run(g)
        self.assertFalse(ok)
        self.assertFalse(g.menu)


if __name__ == "__main__":
    unittest.main()
