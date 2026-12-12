import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import biome


def rpc(b):
    return '[BloxstrapRPC] {"command":"SetRichPresence","data":{"details":"x","largeImage":{"assetId":1,"hoverText":"%s"}}}\n' % b


def write(p, text, mode="a"):
    with open(p, mode, encoding="utf-8") as f:
        f.write(text)


class BiomeLogPick(unittest.TestCase):
    """바이옴 감시가 엉뚱한 로그 (크래시 보고 · 트레이 · 다른 계정) 로 넘어가서 감지가 멈추지 않는지"""

    def setUp(self):
        self.cfg = {"webhooks": [], "player": "erone"}
        self._log, biome._log = biome._log, (lambda m, c="": None)
        self._ttl, biome._LATEST_TTL = biome._LATEST_TTL, 0

    def tearDown(self):
        biome._log, biome._LATEST_TTL = self._log, self._ttl

    def watcher(self, d):
        return biome.BiomeWatcher(lambda: self.cfg, lambda: False, log_dir=d)

    def test_crash_and_tray_logs_are_ignored(self):
        d = tempfile.mkdtemp()
        game = os.path.join(d, "0.1_20261212T000000Z_Player_AAA_last.log")
        write(game, "! Joining game '11111111-2222-3333-4444-555555555555' place 1 at x\n"
                    '"UserId"%3a1%2c"UserName"%3a"Erone"%2c\n' + rpc("NORMAL"), "w")
        time.sleep(0.05)
        crash = os.path.join(d, "0.1_20261212T000100Z_RobloxCrashHandler_BBB.log")
        write(crash, "crash handler\n", "w")
        tray = os.path.join(d, "0.1_20261212T000200Z_Player_CCC_last.log")
        write(tray, "AppState/TrayMode on\n" + "x" * 9000 + "\n", "w")
        bw = self.watcher(d)
        bw.tick()
        self.assertTrue(os.path.samefile(bw.file, game))
        self.assertEqual((bw.current, bw.file_owner), ("NORMAL", "ok"))
        for i in range(3):
            write(crash, "more\n")
            write(tray, "tray tick\n")
            write(game, rpc("WINDY" if i == 2 else "NORMAL"))
            bw.tick()
        self.assertTrue(os.path.samefile(bw.file, game))
        self.assertEqual(bw.current, "WINDY")
        self.assertNotIn("CrashHandler", biome.latest_log(d).name)

    def test_detects_before_the_name_line(self):
        d = tempfile.mkdtemp()
        g = os.path.join(d, "0.1_x_Player_DDD_last.log")
        write(g, "! Joining game '11111111-2222-3333-4444-555555555556' place 1 at x\n" + rpc("NORMAL"), "w")
        bw = self.watcher(d)
        bw.tick()
        write(g, rpc("SNOWY"))
        bw.tick()
        self.assertEqual((bw.current, bw.file_owner), ("SNOWY", None))

    def test_other_account_log_is_skipped(self):
        d = tempfile.mkdtemp()
        mine = os.path.join(d, "0.1_a_Player_M_last.log")
        write(mine, "! Joining game 'aaaaaaaa-2222-3333-4444-555555555555' place 1\n\"UserName\"%3a\"Erone\"\n" + rpc("RAINY"), "w")
        time.sleep(0.05)
        alt = os.path.join(d, "0.1_b_Player_A_last.log")
        write(alt, "! Joining game 'bbbbbbbb-2222-3333-4444-555555555555' place 1\n\"UserName\"%3a\"AltGuy\"\n" + rpc("HELL"), "w")
        bw = self.watcher(d)
        for _ in range(3):
            bw.tick()
        self.assertTrue(os.path.samefile(bw.file, mine))
        self.assertEqual(bw.current, "RAINY")

    def test_relaunch_switches_only_after_join(self):
        d = tempfile.mkdtemp()
        old = os.path.join(d, "0.1_a_Player_OLD_last.log")
        write(old, "! Joining game 'cccccccc-2222-3333-4444-555555555555' place 1\n" + rpc("NORMAL"), "w")
        bw = self.watcher(d)
        bw.tick()
        time.sleep(0.05)
        new = os.path.join(d, "0.1_b_Player_NEW_last.log")
        write(new, "booting\n", "w")
        bw.tick()
        self.assertTrue(os.path.samefile(bw.file, old))
        write(new, "! Joining game 'dddddddd-2222-3333-4444-555555555555' place 1\n" + rpc("HEAVEN"))
        bw.tick()
        self.assertTrue(os.path.samefile(bw.file, new))
        self.assertEqual(bw.current, "HEAVEN")


if __name__ == "__main__":
    unittest.main()
