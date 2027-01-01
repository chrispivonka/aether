# SPDX-License-Identifier: MPL-2.0
"""Disposable loopback origins used only by the Servo integration test."""
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import ssl
import subprocess
import sys
import tempfile
import threading


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.paths.append(self.path)
        routes = {"/start": "/hop", "/hop": "/finish", "/blocked": "/never"}
        if self.path == "/failure":
            # Close before sending response headers, including on retry.
            self.close_connection = True
            return
        if self.path in routes:
            self.send_response(302)
            self.send_header("Location", routes[self.path])
        elif self.path == "/finish":
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
        else:
            self.send_error(404)
            return
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if self.path == "/finish":
            self.wfile.write(b"<!doctype html><title>Local destination</title>")


class Origin(HTTPServer):
    def __init__(self, context=None):
        super().__init__(("127.0.0.1", 0), Handler)
        self.context = context
        self.paths = []
        self.handshakes = []

    def get_request(self):
        sock, address = super().get_request()
        sock.settimeout(5)
        if self.context:
            try:
                sock = self.context.wrap_socket(sock, server_side=True)
            except ssl.SSLError as error:
                self.handshakes.append(error.reason)
                sock.close()
                raise
            self.handshakes.append("accepted")
        return sock, address


def server_context(folder):
    cert, key = Path(folder) / "test.pem", Path(folder) / "key.pem"
    subprocess.run(["openssl", "req", "-new", "-x509", "-newkey", "rsa:2048",
                    "-nodes", "-days", "1", "-subj", "/CN=127.0.0.1",
                    "-addext", "subjectAltName=IP:127.0.0.1",
                    "-addext", "basicConstraints=critical,CA:FALSE",
                    "-keyout", key, "-out", cert], check=True, timeout=15,
                   stderr=subprocess.PIPE)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    return context


def main():
    with tempfile.TemporaryDirectory() as folder, Origin() as http, Origin(server_context(folder)) as tls:
        for server in (http, tls):
            threading.Thread(target=server.serve_forever, daemon=True).start()
        print(http.server_port, tls.server_port, flush=True)
        if sys.stdin.readline().strip() != "verify":
            sys.exit("Incomplete browser test")
        http.shutdown()
        tls.shutdown()
        print("HTTP", http.paths, "TLS", tls.handshakes, file=sys.stderr)
        if http.paths[:4] != ["/start", "/hop", "/finish", "/blocked"]:
            sys.exit("Unexpected redirect traffic")
        if not http.paths[4:] or set(http.paths[4:]) != {"/failure"}:
            sys.exit("Missing connection failure or unexpected HTTP request")
        if tls.paths or len(tls.handshakes) != 2 or any(
                reason not in {"TLSV1_ALERT_UNKNOWN_CA", "SSLV3_ALERT_CERTIFICATE_UNKNOWN",
                               "SSLV3_ALERT_BAD_CERTIFICATE"} for reason in tls.handshakes):
            sys.exit("Expected two certificate alerts and no HTTPS requests")


if __name__ == "__main__":
    main()
