#!/usr/bin/env python3
"""Small linked REST API for the restdb reconstruction benchmark.

Every resource carries its own URL and the URLs of related resources,
and every response has an ETag. That is the friendly case: an API built
to be crawled. Set DELAY_MS to simulate network and server latency.

    python3 mock_api.py [port]
"""
import hashlib
import json
import os
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8077
DELAY = float(os.environ.get("DELAY_MS", "0")) / 1000.0
BASE = f"http://127.0.0.1:{PORT}"

COHORTS = 20
STUDENTS_PER_COHORT = 50
ASSIGNMENTS_PER_STUDENT = 3


def build():
    data = {}
    cohort_urls = []
    sid = 0
    aid = 0
    for c in range(1, COHORTS + 1):
        c_url = f"{BASE}/cohorts/{c}"
        cohort_urls.append(c_url)
        student_urls = []
        for _ in range(STUDENTS_PER_COHORT):
            sid += 1
            s_url = f"{BASE}/students/{sid}"
            student_urls.append(s_url)
            assignment_urls = []
            for k in range(ASSIGNMENTS_PER_STUDENT):
                aid += 1
                a_url = f"{BASE}/assignments/{aid}"
                assignment_urls.append(a_url)
                data[f"/assignments/{aid}"] = {
                    "id": aid,
                    "url": a_url,
                    "student": s_url,
                    "title": f"Project {k + 1}",
                    "grade": 60 + (aid * 7) % 41,
                }
            data[f"/students/{sid}"] = {
                "id": sid,
                "url": s_url,
                "name": f"Student {sid}",
                "cohort": c_url,
                "assignments": assignment_urls,
            }
        data[f"/cohorts/{c}"] = {
            "id": c,
            "url": c_url,
            "name": f"Cohort {c}",
            "students": student_urls,
        }
    data["/cohorts"] = {"url": f"{BASE}/cohorts", "results": cohort_urls}
    out = {}
    for path, obj in data.items():
        body = json.dumps(obj).encode()
        etag = '"' + hashlib.sha1(body).hexdigest()[:16] + '"'
        out[path] = (body, etag)
    return out


DATA = build()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    # Without this, header and body go out as two small writes and Nagle plus
    # delayed ACK adds about 40 ms to every keep-alive response on localhost.
    disable_nagle_algorithm = True

    def do_GET(self):
        if DELAY:
            time.sleep(DELAY)
        hit = DATA.get(self.path)
        if hit is None:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        body, etag = hit
        if self.headers.get("If-None-Match") == etag:
            self.send_response(304)
            self.send_header("ETag", etag)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("ETag", etag)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    server = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    server.daemon_threads = True
    print(f"mock api on {BASE} with {len(DATA)} resources, delay {DELAY * 1000:.0f} ms", flush=True)
    server.serve_forever()
