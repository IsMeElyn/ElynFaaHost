#!/usr/bin/env python3
"""Build and exercise the panel using isolated temporary state."""

import json
import os
import signal
import secrets
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request


def request(base, path, method="GET", body=None, headers=None):
    data = None if body is None else json.dumps(body).encode()
    request_headers = {"content-type": "application/json"} if data else {}
    request_headers.update(headers or {})
    req = urllib.request.Request(base + path, data=data, headers=request_headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=5) as response:
            raw = response.read()
            if not raw:
                body_value = None
            elif "application/json" in response.headers.get("Content-Type", ""):
                body_value = json.loads(raw)
            else:
                body_value = raw
            return response.status, body_value, response.headers
    except urllib.error.HTTPError as error:
        raw = error.read()
        return error.code, json.loads(raw) if raw else None, error.headers


def require(condition, message):
    if not condition:
        raise RuntimeError(message)
    print(f"PASS {message}")


def main():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    with tempfile.TemporaryDirectory(prefix="elynfaahost-smoke-") as temp:
        env = os.environ.copy()
        env.update({
            "ELYNS_HOST": "127.0.0.1",
            "ELYNS_PORT": str(port),
            "ELYNS_DATABASE_URL": f"sqlite://{temp}/panel.sqlite?mode=rwc",
            "ELYNS_BOOTSTRAP_TOKEN": secrets.token_hex(32),
            "RUST_LOG": "warn",
        })
        log = open(os.path.join(temp, "panel.log"), "w", encoding="utf8")
        panel_command = os.environ.get("ELYNS_SMOKE_BINARY")
        if panel_command:
            panel_command = os.path.abspath(panel_command)
            if not os.path.isfile(panel_command):
                raise RuntimeError(f"smoke binary not found: {panel_command}")
            command = [panel_command]
        else:
            command = ["cargo", "run", "-q", "-p", "elynfaahost-panel"]
        process = subprocess.Popen(
            command,
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        base = f"http://127.0.0.1:{port}"
        try:
            deadline = time.monotonic() + 180
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    raise RuntimeError("panel exited during startup; see temporary panel log")
                try:
                    status, health, _ = request(base, "/api/v1/health")
                    if status == 200:
                        break
                except (urllib.error.URLError, TimeoutError):
                    time.sleep(0.5)
            else:
                raise RuntimeError("panel did not become ready within 180 seconds")
            require(health == {"status": "ok", "database": "ok"}, "panel starts and SQLite migrations initialize")
            status, page, _ = request(base, "/")
            require(status == 200 and b"ElynFaaHost" in page, "panel serves the built dashboard without Vite")

            status, _, _ = request(base, "/api/v1/auth/setup", "POST", {"username": "smoke-admin", "password": "Smoke-test-password-123!"}, {"authorization": f"Bearer {env['ELYNS_BOOTSTRAP_TOKEN']}"})
            require(status == 201, "first administrator setup succeeds")
            status, _, response_headers = request(base, "/api/v1/auth/login", "POST", {"username": "smoke-admin", "password": "Smoke-test-password-123!"})
            cookie = response_headers.get("Set-Cookie", "").split(";", 1)[0]
            require(status == 200 and cookie.startswith("elyn_session="), "login issues a session cookie")
            session = {"cookie": cookie}
            status, user, _ = request(base, "/api/v1/auth/me", headers=session)
            require(status == 200 and user["username"] == "smoke-admin", "session authenticates the current user")

            status, created, _ = request(base, "/api/v1/auth/tokens", "POST", {"name": "smoke-read", "scopes": ["read"], "expires_in_days": 1}, session)
            require(status == 201 and len(created["secret"]) == 64, "scoped API token is created and returned once")
            api_headers = {"authorization": f"Bearer {created['secret']}"}
            status, token_user, _ = request(base, "/api/v1/auth/me", headers=api_headers)
            require(status == 200 and token_user["username"] == "smoke-admin", "API token authenticates without a browser session")
            status, _, _ = request(base, "/api/v1/nodes", "POST", {"name": "must-be-denied"}, api_headers)
            require(status == 403, "read-scoped token cannot provision a node")
            status, _, _ = request(base, f"/api/v1/auth/tokens/{created['token']['id']}", "DELETE", headers=session)
            require(status == 204, "API token revocation succeeds")
            status, _, _ = request(base, "/api/v1/auth/me", headers=api_headers)
            require(status == 401, "revoked token is rejected immediately")
        finally:
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
            log.close()


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        raise SystemExit(f"SMOKE TEST FAILED: {exc}") from exc
