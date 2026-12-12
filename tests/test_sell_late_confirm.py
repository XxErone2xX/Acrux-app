import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import sell


class FakeMover:
    """이동기 흉내: 누른 위치만 기록"""
    _acc = 0.0

    def __init__(self):
        self.clicks = []

    def running(self):
        return False

    def __getattr__(self, name):
        return lambda *a, **k: 0.0

    def _click(self, pos):
        self.clicks.append(("click", tuple(pos)))


POS = {"dialog_pos": [0.5, 0.8], "sell_fish_pos": [0.5, 0.7], "first_fish_pos": [0.6, 0.3],
       "sell_all_pos": [0.2, 0.8], "confirm_sell_pos": [0.45, 0.6], "shop_close_pos": [0.9, 0.1], "sell_max": 5}


class LateConfirm(unittest.TestCase):
    """물고기가 많아 확인창이 늦게 떠도 '팔 물고기 없음' 으로 상점을 닫지 않는지"""

    def run_sell(self, confirms, open_states):
        mv = FakeMover()
        s = sell.Seller(mv, lambda: dict(POS), lambda: {"places": []}, lambda *a: None)
        presses = []
        with patch.object(sell.Seller, "missing", lambda self: None), \
             patch.object(sell.Seller, "_place_index", lambda self, k: 0), \
             patch.object(sell.Seller, "_green", lambda self, pos: 0.0), \
             patch.object(sell.Seller, "_wait_confirm", lambda self, pos, before, t, m: confirms.pop(0) if confirms else None), \
             patch.object(sell.Seller, "_confirm_open", lambda self, pos, before: open_states.pop(0) if open_states else False), \
             patch.object(sell.Seller, "_press", staticmethod(lambda m, pos: presses.append(tuple(pos)))), \
             patch.object(sell, "skip_dialog", lambda *a, **k: None), \
             patch.object(sell.macro, "key_tap", lambda *a, **k: None), \
             patch.object(sell.macro, "mark_moved", lambda: None):
            sold = s.run()
        return sold, presses, mv.clicks

    def test_late_confirm_is_sold(self):
        # 1종류: 확인창이 첫 대기엔 안 뜨고 두 번째에 뜸 → 판매 · 2종류째는 없음 (두 번 다 안 뜸)
        sold, presses, clicks = self.run_sell([None, POS["confirm_sell_pos"], None, None], [False, False, False])
        self.assertEqual(sold, 1)
        self.assertIn(tuple(POS["confirm_sell_pos"]), presses)

    def test_confirm_still_open_before_closing_shop(self):
        # 확인창이 대기 시간보다 더 늦게 떠서 상점을 닫으려는 순간 떠 있음 → X 대신 Sell 먼저
        sold, presses, clicks = self.run_sell([None, None], [True, False])
        self.assertEqual(presses[-1], tuple(POS["confirm_sell_pos"]))
        self.assertEqual(clicks[-1], ("click", tuple(POS["shop_close_pos"])))


if __name__ == "__main__":
    unittest.main()
