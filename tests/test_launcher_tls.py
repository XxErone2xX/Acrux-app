import hashlib
import http.server
import io
import json
import os
from pathlib import Path
import shutil
import ssl
import subprocess
import tempfile
import threading
import unittest
from unittest import mock
from urllib.error import URLError

from launcher import launcher


class ReleasePolicy(unittest.TestCase):
    def test_release_origins_and_manifest_must_match(self):
        for host in launcher.RELEASE_AUTHORITIES:
            launcher.check_release_url("https://" + host + "/asset", "redirect")
        with self.assertRaises(ValueError):
            launcher.check_release_url("https://example.invalid/asset", "redirect")
        rel = {"tag_name": "v3.3.15", "assets": [{"name": "release.json"}, {"name": "app.zip"}]}
        with mock.patch.object(launcher, "get_json", side_effect=[rel, {"version": "3.3.15"}]):
            _, files = launcher.release_files()
        self.assertEqual(files["app.zip"], f"https://github.com/{launcher.REPO}/releases/download/v3.3.15/app.zip")
        with mock.patch.object(launcher, "get_json", side_effect=[rel, {"version": "3.3.14"}]):
            with self.assertRaisesRegex(ValueError, "version mismatch"):
                launcher.release_files()

    def test_size_limits_do_not_require_a_content_length(self):
        with mock.patch.object(launcher, "open_release", return_value=io.BytesIO(b"12345")), \
                mock.patch.object(launcher, "MAX_RELEASE_JSON", 4):
            with self.assertRaisesRegex(ValueError, "metadata too large"):
                launcher.get_json(launcher.API)
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder) / "file"
            for headers in [{}, {"Content-Length": "5"}]:
                stream = io.BytesIO(b"12345")
                stream.headers = headers
                with mock.patch.object(launcher, "open_release", return_value=stream), \
                        mock.patch.object(launcher, "MAX_DOWNLOAD", 4):
                    with self.assertRaisesRegex(ValueError, "file too large"):
                        launcher.download(launcher.API, target, lambda _: None, "0" * 64)
                self.assertLessEqual(target.stat().st_size, 4)

    def test_incomplete_digest_is_rejected_before_download(self):
        with mock.patch.object(launcher, "open_release") as request:
            with self.assertRaises(RuntimeError):
                launcher.download(launcher.API, "app.zip", lambda _: None, "?" * 64)
            request.assert_not_called()

    def test_failed_release_check_keeps_the_existing_installation(self):
        ui = mock.Mock()
        self.enterContext(mock.patch.object(launcher, "read_state", return_value={"version": "3.3.15"}))
        self.enterContext(mock.patch.object(launcher.os.path, "exists", return_value=True))
        self.enterContext(mock.patch.object(launcher, "release_files", side_effect=ValueError("version mismatch")))
        self.enterContext(mock.patch.object(launcher.time, "sleep"))
        install = self.enterContext(mock.patch.object(launcher, "install_zip"))
        launcher_update = self.enterContext(mock.patch.object(launcher, "self_update"))
        save = self.enterContext(mock.patch.object(launcher, "write_state"))
        launcher.update(ui)
        ui.set.assert_called_with(launcher.T["offline"], None)
        install.assert_not_called()
        launcher_update.assert_not_called()
        save.assert_not_called()


class Handler(http.server.BaseHTTPRequestHandler):
    payload = b"release file"

    def do_GET(self):
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/asset")
            self.end_headers()
            return
        if self.path == "/downgrade":
            self.send_response(302)
            self.send_header("Location", "http://localhost/asset")
            self.end_headers()
            return
        body = json.dumps({"launcher": 11}).encode() if self.path == "/manifest" else self.payload
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


@unittest.skipUnless(shutil.which("openssl"), "requires OpenSSL to generate a temporary test CA")
class LauncherTLS(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.root = Path(folder.name)

        def openssl(*args):
            subprocess.run(["openssl", *args], cwd=cls.root, check=True, capture_output=True)

        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=Acrux test CA", "-addext", "basicConstraints=critical,CA:TRUE",
                "-addext", "keyUsage=critical,keyCertSign,cRLSign", "-out", "ca.pem", "-keyout", "ca.key")
        openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=localhost",
                "-out", "server.csr", "-keyout", "server.key")
        (cls.root / "extensions").write_text("subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n"
                                             "basicConstraints=CA:FALSE\nauthorityKeyIdentifier=keyid\n")
        openssl("x509", "-req", "-in", "server.csr", "-CA", "ca.pem", "-CAkey", "ca.key",
                "-CAcreateserial", "-days", "1", "-extfile", "extensions", "-out", "server.pem")
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        cls.addClassCleanup(server.server_close)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(cls.root / "server.pem", cls.root / "server.key")
        server.socket = context.wrap_socket(server.socket, server_side=True)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        cls.addClassCleanup(thread.join)
        cls.addClassCleanup(server.shutdown)
        cls.url = f"https://localhost:{server.server_port}"

    def setUp(self):
        launcher.release_opener.cache_clear()
        self.addCleanup(launcher.release_opener.cache_clear)
        self.enterContext(mock.patch.dict(os.environ, {"no_proxy": "localhost,127.0.0.1"}))
        # Replace only the destination list. Keep real certificate and hostname checks.
        port = self.url.rsplit(":", 1)[1]
        self.enterContext(mock.patch.object(launcher, "RELEASE_AUTHORITIES",
                                            {f"localhost:{port}", f"127.0.0.1:{port}"}))

    def test_metadata_and_redirected_download_use_bundled_roots_and_check_digest(self):
        self.enterContext(mock.patch("certifi.where", return_value=str(self.root / "ca.pem")))
        self.assertEqual(launcher.get_json(self.url + "/manifest"), {"launcher": 11})
        target = self.root / "received"
        digest = hashlib.sha256(Handler.payload).hexdigest()
        launcher.download(self.url + "/redirect", target, lambda _: None, digest)
        self.assertEqual(target.read_bytes(), Handler.payload)
        with self.assertRaisesRegex(RuntimeError, "checksum mismatch"):
            launcher.download(self.url + "/asset", target, lambda _: None, "0" * 64)
        with self.assertRaisesRegex(ValueError, "insecure release redirect"):
            launcher.get_json(self.url + "/downgrade")

    def test_unknown_issuer_is_rejected(self):
        with self.assertRaises(URLError) as failure:
            launcher.get_json(self.url + "/manifest")
        self.assertIsInstance(failure.exception.reason, ssl.SSLCertVerificationError)

    def test_trusted_chain_still_requires_matching_hostname(self):
        self.enterContext(mock.patch("certifi.where", return_value=str(self.root / "ca.pem")))
        with self.assertRaises(URLError) as failure:
            launcher.get_json(self.url.replace("localhost", "127.0.0.1") + "/manifest")
        self.assertIsInstance(failure.exception.reason, ssl.SSLCertVerificationError)
