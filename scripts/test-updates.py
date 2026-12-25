"""Rehearse release delivery on loopback with a trusted, notarized stable DMG."""
import argparse
import hashlib
import http.client
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import platform
import re
import shutil
import ssl
import subprocess
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[1]
TEST = "editor::updates::tests::controlled_release_feed"
# An app only accepts the image for its own processor.
TARGETS = {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"}


def verify(image):
    digest = hashlib.sha256()
    with image.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    if image.stat().st_size == 0 or image.with_suffix(".dmg.sha256").read_text().strip() != (
        f"{digest.hexdigest()}  {image.name}"
    ):
        raise SystemExit(f"Empty or mismatched release pair at {image}")


def deliver(image, version, temp):
    pair = [image, image.with_suffix(".dmg.sha256")]
    routes = {"/" + p.name: p for p in pair}
    feed = temp / "release.json"
    feed.write_text(json.dumps({
        "tag_name": "v" + version, "prerelease": False, "draft": False,
        "assets": [{"name": p.name, "size": p.stat().st_size, "state": "uploaded"} for p in pair],
    }))
    routes["/repos/0xymg/notepadrr/releases/latest"] = feed

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            source = routes.get(self.path)
            if source is None:
                self.send_error(404)
                return
            with source.open("rb") as stream:
                self.send_response(200)
                self.send_header("Content-Length", str(source.stat().st_size))
                self.end_headers()
                shutil.copyfileobj(stream, self.wfile)

    # Keep certificate trust local to this one client. Nothing enters Keychain.
    config, key, cert = (temp / name for name in ("local.cnf", "local.key", "local.crt"))
    config.write_text("[req]\nprompt=no\ndistinguished_name=dn\nx509_extensions=ext\n"
                      "[dn]\nCN=127.0.0.1\n[ext]\nsubjectAltName=IP:127.0.0.1\n")
    subprocess.run(["openssl", "req", "-new", "-x509", "-newkey", "rsa:2048", "-nodes",
                    "-days", "1", "-config", config, "-keyout", key, "-out", cert],
                   check=True, stderr=subprocess.PIPE)
    server_tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    server_tls.load_cert_chain(cert, key)
    client_tls = ssl.create_default_context(cafile=str(cert))
    downloaded = temp / "download"
    downloaded.mkdir()
    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        server.socket = server_tls.wrap_socket(server.socket, server_side=True)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            for path, source in reversed(routes.items()):
                conn = http.client.HTTPSConnection(*server.server_address, context=client_tls, timeout=15)
                try:
                    conn.request("GET", path)
                    response = conn.getresponse()
                    if response.status != 200:
                        raise SystemExit(f"HTTP {response.status} for {path}")
                    with (downloaded / source.name).open("xb") as out:
                        shutil.copyfileobj(response, out)
                finally:
                    conn.close()
        finally:
            server.shutdown()
            worker.join()
    verify(downloaded / image.name)
    if (downloaded / feed.name).read_bytes() != feed.read_bytes():
        raise SystemExit("Release metadata changed during delivery")
    return downloaded / feed.name


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("--test-binary", type=Path, help="Prebuilt GPUI unit test executable")
    parser.add_argument("--save-to", type=Path, help="New directory for the verified download")
    args = parser.parse_args()
    image = args.image.resolve()
    match = re.fullmatch(r"NotepadRR-(\d+\.\d+\.\d+)-[1-9]\d*-(arm64|x86_64)-notarized\.dmg", image.name)
    if not match:
        parser.error("Expected a stable, notarized DMG and its adjacent .sha256")
    verify(image)
    with tempfile.TemporaryDirectory() as work:
        feed = deliver(image, match[1], Path(work))
        target = [] if match[2] == platform.machine() else ["--target", TARGETS[match[2]]]
        command = ([args.test_binary.resolve()] if args.test_binary else
                   ["scripts/gpui.sh", "test", "--locked", "--bin", "rspad-gpui", *target, "--"])
        result = subprocess.run([*command, "--ignored", "--exact", TEST], cwd=ROOT, check=True,
                                env=dict(os.environ, NRR_TEST_RELEASE_FEED=str(feed)),
                                stdout=subprocess.PIPE, text=True)
        print(result.stdout)
        if "1 passed" not in result.stdout:
            raise SystemExit("The GPUI release feed test did not run")
        if args.save_to:
            shutil.copytree(feed.parent, args.save_to)
    print("PASS local HTTPS delivery, checksum, release selection and retry")


if __name__ == "__main__":
    main()
