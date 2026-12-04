import hashlib
import http.server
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
