import contextlib
import copy
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import app
import core
import move
import sell


class RouteTests(unittest.TestCase):
    def setUp(self):
        directory = self.enterContext(tempfile.TemporaryDirectory())
        self.enterContext(patch.object(core, "CONFIG_PATH", Path(directory) / "config.json"))
        bridge = self.bridge = app.Bridge.__new__(app.Bridge)
        bridge.lock, bridge.save_lock = threading.Lock(), threading.Lock()
        bridge.mod_keys, bridge.locked_keys = set(), set()
        bridge.routes_version = 0
        bridge.data = core.normalize({})
        bridge.cfg = core.Config(bridge.data)
        bridge._on_log = Mock()
        self.input = Mock()
        self.enterContext(patch.object(move, "macro", self.input))
        self.enterContext(patch.object(app.macro, "set_ocr_mode"))
        self.mover = bridge.mover = move.Mover(lambda: {}, lambda: bridge.data["move"],
                                                bridge._on_log, set_route=bridge._set_route)
        self.mover.go_base = Mock()
        self.mover._rect = Mock(return_value=(0, 0, 800, 600))
        self.mover._wait = self.mover._until = Mock()
        self.seller = sell.Seller(self.mover, lambda: {}, self.mover.get_move, bridge._on_log)
        self.seller._borrow = lambda stop: contextlib.nullcontext(self.mover)
        self.mover.base_missing = lambda: None
        self.fish = self.seller._place_index("fish_spot")

    def record(self, key, held_from_start=False):
        clock = Mock()
        ticks = iter(range(6))
        tick = 0

        def advance(_):
            nonlocal tick
            tick = next(ticks) + 1

        def pressed(k):
            if k == "f6":
                return tick == 4
            return k == key and (held_from_start or tick >= 1) and tick < 3

        clock.perf_counter.side_effect = clock.time.side_effect = lambda: tick * 0.05
        clock.sleep.side_effect = advance
        self.input.key_down_now.side_effect = pressed
        self.input.mouse_down_now.return_value = False
        self.input.roblox_window_cached.return_value = None
        with patch.object(move, "time", clock):
            return self.mover.record(self.fish)

    def playback(self):
        self.input.key_down.reset_mock()
        self.mover.go_place(self.fish)
        self.seller.go_fish()
        return [call.args[0] for call in self.input.key_down.call_args_list]

    def test_stale_settings_after_recording(self):
        self.record("w")
        stale = copy.deepcopy(self.bridge.data["move"])
        self.record("d")
        stale["margin"] = 0.8
        for patch_data in (stale, {"w_time": 1.5}):
            self.bridge.api_set_config({"patch": {"move": patch_data}})
        self.assertEqual(self.playback(), ["d", "d"])
        self.bridge.data = core.load_config()
        self.assertEqual(self.playback(), ["d", "d"])
        self.assertEqual(self.bridge.data["move"]["margin"], 0.8)
        self.assertEqual(self.bridge.data["move"]["w_time"], 1.5)

    def test_already_held_key_and_empty_recording(self):
        self.record("w")
        route = self.record("d", held_from_start=True)
        self.assertEqual(route["ev"], [[0.0, "d", 1], [0.15, "d", 0]])
        with self.assertRaisesRegex(RuntimeError, "아무 키도"):
            self.record(None)
        self.assertEqual(self.playback(), ["d", "d"])

    def test_place_metadata_and_stale_clear(self):
        self.record("w")
        def edit(action, **values):
            return self.bridge.api_move_edit_place({"feat": "mpop", "action": action,
                                                    "routes_version": self.bridge.routes_version, **values})
        created = edit("add")
        place = len(created["move"]["places"]) - 1
        self.bridge._set_route(place, {"ev": [[0, "a", 1], [0.1, "a", 0]], "len": 0.1})
        renamed = edit("rename", place=place, name="custom")["move"]["places"][place]
        self.assertEqual((renamed["name"], renamed["route"]["ev"][0][1]), ("custom", "a"))
        old = self.bridge.api_move_get({})["move"]
        self.bridge.api_move_route_clear({"place": self.fish})
        self.bridge.api_set_config({"patch": {"move": old}})
        self.assertIsNone(core.load_config()["move"]["places"][self.fish]["route"])
        self.assertEqual(len(edit("delete", place=place)["move"]["places"]), place)


if __name__ == "__main__":
    unittest.main()
