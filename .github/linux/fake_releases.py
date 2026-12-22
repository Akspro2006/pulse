"""Stands in for github.com/…/releases with a newer version, so the updater's whole path can be
tested. For GitHub Actions only. Usage: fake_releases.py <folder with the downloads>"""
import http.server
import os
import sys

FOLDER = sys.argv[1]


class Releases(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/releases/latest":
            self.send_response(302)
            self.send_header("Location", "/releases/tag/v99.0.0")
            self.end_headers()
            return
        name = os.path.basename(self.path)
        file = os.path.join(FOLDER, name)
        data = b"" if self.path == "/releases/tag/v99.0.0" else open(file, "rb").read() if os.path.exists(file) else None
        self.send_response(404 if data is None else 200)
        self.end_headers()
        self.wfile.write(data or b"")


http.server.HTTPServer(("127.0.0.1", 8099), Releases).serve_forever()
