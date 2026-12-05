#!/usr/bin/env python3
"""Exercise the shipped renderer protocol with a loopback-only web fixture."""

import http.server
import json
import os
from pathlib import Path
import select
import struct
import subprocess
import sys
import threading
import time

FIRST = rb"""
<!doctype html><meta charset=utf-8><style>
html, body { margin: 0; }
body { background: #1f65bd; }
input, a { position: absolute; left: 8px; font: 16px sans-serif; }
input { top: 8px; width: 180px; }
#next { top: 48px; } #local { top: 80px; }
#top { height: 360px; } #lower { height: 1000px; background: #c19131; }
</style>
<input aria-label="Text">
<a id="next" href="/next">Next page</a>
<a id="local" href="file:///etc/hosts">Local file</a>
<div id="top"></div>
<div id="lower"></div>
<script>
document.querySelector("input").oninput = (event) => {
    document.body.style.background =
        event.target.value === "Hello \u4e16\u754c" ? "#307641" : "#1f65bd";
};
</script>
"""
NEXT = b'<!doctype html><style>body { background: #7a436e }</style><h1>Second page</h1>'


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path not in {"/start", "/next"}:
            self.send_error(404)
            return
        with self.server.request_count_lock:
            self.server.request_counts[self.path] = self.server.request_counts.get(self.path, 0) + 1
        page = FIRST if self.path == "/start" else NEXT
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(page)))
        self.end_headers()
        self.wfile.write(page)

    def log_message(self, *_):
        pass


class Browser:
    width = 480
    height = 260

    def __init__(self, process):
        self.process = process
        self.page = {}
        self.frame = None

    def read(self, size):
        fd = self.process.stdout.fileno()
        result = bytearray()
        deadline = time.monotonic() + 15
        while len(result) < size:
            remaining = max(0, deadline - time.monotonic())
            if not select.select([fd], [], [], remaining)[0]:
                raise TimeoutError("renderer did not reply")
            data = os.read(fd, size - len(result))
            if not data:
                raise EOFError("renderer exited")
            result.extend(data)
        return result

    def tick(self, *commands):
        data = json.dumps({
            "version": 1,
            "viewport": {"width": self.width, "height": self.height, "scale": 1.0},
            "focused": True,
            "commands": commands,
        }).encode()
        self.process.stdin.write(struct.pack("<I", len(data)) + data)
        self.process.stdin.flush()
        size, = struct.unpack("<I", self.read(4))
        assert 0 < size <= 256 * 1024, f"invalid reply size: {size}"
        reply = json.loads(self.read(size))
        assert reply["version"] == 1, reply
        self.page = reply["page"]
        if reply["frame"]:
            self.frame = self.read(self.width * self.height * 4)

    def pixel(self, x=300, y=125):
        if self.frame is None:
            return None
        offset = (y * self.width + x) * 4
        return tuple(self.frame[offset:offset + 4])

    def click(self, x, y):
        point = [x / self.width, y / self.height]
        self.tick({"Move": point}, {"Button": {"point": point, "button": 0, "pressed": True}})
        self.tick({"Button": {"point": point, "button": 0, "pressed": False}})

    def until(self, description, predicate):
        deadline = time.monotonic() + 12
        while not predicate():
            if time.monotonic() >= deadline:
                raise AssertionError(f"{description}: page={self.page!r}, pixel={self.pixel()!r}")
            time.sleep(0.033)
            self.tick()


def key(browser, name, pressed):
    browser.tick({"Key": {
        "name": name,
        "pressed": pressed,
        "repeat": False,
        "modifiers": {"alt": False, "ctrl": False, "shift": False, "meta": False},
    }})


def test(browser, server):
    base = f"http://127.0.0.1:{server.server_port}"
    browser.tick({"Navigate": f"{base}/start"})
    browser.until("renders the first page", lambda: browser.pixel() == (31, 101, 189, 255))
    browser.click(30, 80)
    browser.until("blocks a file: link", lambda:
                  browser.page["blocked"] and browser.page["url"] == f"{base}/start")
    browser.click(35, 18)
    browser.tick({"Text": "Hello 世界"})
    browser.until("types into the focused input", lambda: browser.pixel() == (48, 118, 65, 255))
    key(browser, "Backspace", True)
    key(browser, "Backspace", False)
    browser.until("deletes a character", lambda: browser.pixel() == (31, 101, 189, 255))
    browser.tick({"Text": "界"})
    browser.until("retypes the character", lambda: browser.pixel() == (48, 118, 65, 255))

    browser.tick({"Wheel": {"point": [0.6, 0.6], "delta": [0.0, -550.0]}})
    browser.until("scrolls the page", lambda: browser.pixel() == (193, 145, 49, 255))
    browser.tick({"Wheel": {"point": [0.6, 0.6], "delta": [0.0, 700.0]}})
    browser.until("scrolls back", lambda: browser.pixel() == (48, 118, 65, 255))

    browser.click(30, 50)
    browser.until("navigates by clicking a link", lambda:
                  browser.page["url"] == f"{base}/next" and browser.pixel() == (122, 67, 110, 255))
    browser.tick("Back")
    browser.until("goes back", lambda: browser.page["url"] == f"{base}/start" and browser.page["forward"])
    browser.tick("Forward")
    browser.until("goes forward", lambda: browser.page["url"] == f"{base}/next" and browser.page["back"])

    with server.request_count_lock:
        before_reload = server.request_counts["/next"]
    browser.tick("Reload")
    def reloaded():
        with server.request_count_lock:
            return server.request_counts["/next"] > before_reload
    browser.until("reloads from the server", reloaded)

    browser.width, browser.height = 320, 200
    browser.frame = None
    browser.until("paints at the resized viewport dimensions",
                  lambda: browser.pixel() == (122, 67, 110, 255))


def main():
    binary = Path(sys.argv[1]).resolve(strict=True)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site) as server:
        server.request_counts = {}
        server.request_count_lock = threading.Lock()
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
                try:
                    test(Browser(process), server)
                    process.stdin.close()
                    assert process.wait(timeout=5) == 0, "renderer did not shut down on EOF"
                finally:
                    if process.poll() is None:
                        process.kill()
        finally:
            server.shutdown()
            thread.join()
    print("Servo rendered, typed, scrolled, navigated, reloaded, resized and shut down.")


if __name__ == "__main__":
    main()
