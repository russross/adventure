#!/usr/bin/env python3

from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from functools import partial
import sys


class Handler(SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        super().end_headers()


if __name__ == "__main__":
    directory, port = sys.argv[1:]
    with ThreadingHTTPServer(("127.0.0.1", int(port)), partial(Handler, directory=directory)) as server:
        server.serve_forever()
