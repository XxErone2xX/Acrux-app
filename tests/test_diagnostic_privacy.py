import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import app
import core


class DiagnosticPrivacy(unittest.TestCase):
    def test_messages_are_safe_before_display_export_and_truncation(self):
        bridge = app.Bridge.__new__(app.Bridge)
        bridge.lock, bridge.logs, bridge.seq, bridge.data = threading.Lock(), [], 0, {}
        msg = "복귀 roblox://placeId=1&linkCode=demoA https://example.invalid/demoB 완료"
        bridge._on_log(msg, "g")
        bridge._on_status("idle", "Authorization: Bearer demoC")
        self.assertEqual(bridge.logs[0][2:], ("복귀 [링크] [링크] 완료", "g"))
        self.assertEqual(bridge.status, ("idle", "[비공개]"))
        bridge.logs.append((2, 0, "a" * 180 + " HTTPS://example.invalid/demoD", ""))
        self.assertEqual(bridge._dc_state("logs")["logs"][-1][1], "a" * 180 + " [링크]")

    def test_private_server_destination_is_only_passed_to_the_os(self):
        link = "https://www.roblox.com/share?code=example123&type=Server"
        with patch.object(core.os, "startfile", create=True) as start, \
                patch.object(core, "expect_roblox_close"), patch.object(core.Bus, "on_log") as log:
            core.open_link(link)
        start.assert_called_once_with(core.to_deeplink(link))
        log.assert_called_once_with("복귀 링크 실행", "g")

    def test_crash_log_preserves_diagnostics_but_not_link_or_credentials(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "log"
            with patch.object(app, "LOG_FILE", path):
                app.write_crash('HTTP 403 https://example.invalid/demo1\n"token": "demo2"\nCookie: demo3\n타일 4 (8, 9)')
            text = path.read_text(encoding="utf-8")
            self.assertNotIn("demo", text)
            self.assertIn("HTTP 403", text)
            self.assertIn("타일 4 (8, 9)", text)

    def test_redaction_is_stable_and_does_not_change_ordinary_messages(self):
        for value in ["Bearer demo", "linkCode=demo", "privateServerLink=demo",
                      "ps_link: demo", "roblox-player:demo", "access_token=demo", "webhook: demo"]:
            safe = core.diagnostic_text(value)
            self.assertNotIn("demo", safe)
            self.assertEqual(core.diagnostic_text(safe), safe)
        self.assertEqual(core.diagnostic_text("HTTP 429 · tile 5 (89, 25)"), "HTTP 429 · tile 5 (89, 25)")
