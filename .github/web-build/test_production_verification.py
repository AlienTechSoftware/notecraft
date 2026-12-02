"""Exercise the deployed-site verification over HTTP with temporary release files."""

import functools
import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import textwrap
import threading
import unittest
import zipfile


WORKFLOW = Path(__file__).resolve().parents[1] / "workflows/website-deploy.yml"
VERSION = "0.0.25"
SOURCE = "a" * 40
NOTEBOOK_PAGES = (
    "html/_node.toml",
    "cmgfm/_node.toml",
    "html/00-start/welcome/index.html",
    "cmgfm/00-start/welcome/index.md",
)


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_args):
        pass


def write_site(root):
    demo = root / "demo"
    demo.mkdir(parents=True)
    identity = json.dumps({"source_sha": SOURCE, "version": VERSION})
    (root / "release-identity.json").write_text(identity, encoding="utf-8")
    (demo / "index.html").write_text('<script src="./notecraft-aa.wasm"></script>', encoding="utf-8")
    (demo / "notecraft-aa.wasm").write_bytes(b"\0asm" + VERSION.encode())
    with zipfile.ZipFile(demo / "welcome-notebook.zip", "w") as archive:
        for name in NOTEBOOK_PAGES:
            archive.writestr(zipfile.ZipInfo(name), f"Welcome to NoteCraft (Ver {VERSION})")


class ProductionVerification(unittest.TestCase):
    def test_exact_source_and_bytes_are_required(self):
        script = WORKFLOW.read_text(encoding="utf-8").split("python3 - <<'PY'\n", 1)[1]
        verifier = textwrap.dedent(script.rsplit("\n          PY", 1)[0])
        with tempfile.TemporaryDirectory() as temp:
            workspace = Path(temp)
            live = workspace / "live"
            write_site(workspace / "website")
            write_site(live)
            handler = functools.partial(QuietHandler, directory=live)
            with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
                worker = threading.Thread(target=server.serve_forever)
                worker.start()
                try:
                    base = f"http://127.0.0.1:{server.server_port}"
                    verifier = verifier.replace("https://notecraft.cloud", base)
                    verifier = verifier.replace("range(1, 13)", "range(1, 2)").replace("time.sleep(10)", "time.sleep(0)")
                    env = dict(os.environ, GITHUB_WORKSPACE=str(workspace), NOTECRAFT_VERSION=VERSION, VERIFY_QUERY=SOURCE)
                    self.verify(verifier, env)
                    changes = (
                        ("release-identity.json", json.dumps({"source_sha": "b" * 40, "version": VERSION}).encode(), "source commit"),
                        ("demo/notecraft-aa.wasm", b"\0asm different bytes " + VERSION.encode(), "live WASM digest"),
                        ("demo/welcome-notebook.zip", b"different bytes", "notebook digest"),
                    )
                    for relative, replacement, error in changes:
                        with self.subTest(relative=relative):
                            file = live / relative
                            original = file.read_bytes()
                            file.write_bytes(replacement)
                            try:
                                self.verify(verifier, env, error)
                            finally:
                                file.write_bytes(original)
                finally:
                    server.shutdown()
                    worker.join()

    def verify(self, verifier, env, error=None):
        run = subprocess.run([sys.executable, "-c", verifier], env=env, capture_output=True, text=True, timeout=15)
        if error is None:
            self.assertEqual(run.returncode, 0, run.stderr)
        else:
            self.assertEqual(run.returncode, 1, run.stderr)
            self.assertIn(error, run.stderr)


if __name__ == "__main__":
    unittest.main()
