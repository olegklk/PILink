#!/usr/bin/env python3
"""
PI harness dispatcher — a single control-plane process that manages one
persistent relay+harness PER project.

Why: the app (on Mac or Anbernic) connects to ONE dispatcher at
PI_RPC_HOST:9900. The dispatcher spawns/kills/monitors per-project
`pi_relay.py --persistent` harnesses and hands the app the port to connect
to for RPC traffic. This makes project switching uniform across platforms:
the app never spawns relays itself, it just asks the dispatcher.

Run manually on the Mac (a launchd daemon can come later):
    python3 pi_dispatcher.py [--port 9900] [--bind 0.0.0.0]

Control protocol (JSONL, one line per message):

  app → dispatcher:
    {"type":"harness_request","cwd":"/abs/path"}   ensure harness running
    {"type":"harness_stop","cwd":"/abs/path"}       stop+reap a harness
    {"type":"harness_status","cwd":"/abs/path"}     query one harness
    {"type":"harness_list"}                         list all harnesses
    {"type":"path_validate","path":"/abs/path"}     check if directory exists
    {"type":"ping"}                                 health check

  dispatcher → app:
    {"type":"harness_info","cwd":...,"port":NNNN,"status":"running|starting|failed","pid":NNN}
    {"type":"harness_list","entries":[{"cwd":...,"port":...,"status":...}, ...]}
    {"type":"path_valid","path":...,"exists":true|false}
    {"type":"ack","cmd":"harness_stop","cwd":...}
    {"type":"pong"}
    {"type":"error","message":"..."}
"""

import argparse
import errno
import json
import os
import select
import signal
import socket
import subprocess
import sys
import time

DEFAULT_PORT = 9900
DEFAULT_BIND = "0.0.0.0"
RELAY_SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pi_relay.py")
# How long to wait for a freshly spawned relay to start accepting connections.
HARNESS_READY_TIMEOUT = 12.0


def sanitize_cwd(cwd):
    """Match pi_relay.session_dir_for: '--' + segments joined by '-' + '--'."""
    parts = [p for p in cwd.split("/") if p]
    return "--" + "-".join(parts) + "--"


def pid_alive(pid):
    if pid <= 0:
        return False
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def port_listening(port, host="127.0.0.1"):
    s = socket.socket()
    s.settimeout(0.5)
    try:
        s.connect((host, port))
        return True
    except OSError:
        return False
    finally:
        s.close()


def free_port():
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


class Dispatcher:
    """Owns the per-project harness registry and spawns/kills relays."""

    def __init__(self, log=print):
        # cwd -> {"port": int, "pid": int, "proc": Popen, "cwd": str}
        self._harnesses = {}
        self._log = log

    # ── harness lifecycle ────────────────────────────────────────────────

    def _status(self, info):
        if not pid_alive(info["pid"]):
            return "dead"
        if not port_listening(info["port"]):
            return "starting"
        return "running"

    def _prune_dead(self, cwd):
        info = self._harnesses.get(cwd)
        if info and not pid_alive(info["pid"]):
            self._log(f"[dispatcher] pruning dead harness for {cwd} (pid {info['pid']})")
            del self._harnesses[cwd]
            return True
        return False

    def request(self, cwd):
        """Ensure a harness for cwd is running. Returns (port, status, pid)."""
        cwd = os.path.expanduser(cwd)
        info = self._harnesses.get(cwd)
        if info is not None:
            if self._status(info) == "running":
                return info["port"], "running", info["pid"]
            if self._status(info) == "dead":
                self._prune_dead(cwd)
                info = None

        if info is None:
            port = free_port()
            self._log(f"[dispatcher] spawning harness for {cwd} on port {port}")
            try:
                proc = subprocess.Popen(
                    [sys.executable, RELAY_SCRIPT,
                     "--persistent", "--port", str(port),
                     "--cwd", cwd],
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    start_new_session=True,  # detach: survives dispatcher exit
                )
            except Exception as e:
                self._log(f"[dispatcher] spawn failed for {cwd}: {e}")
                return None, "failed", 0
            self._harnesses[cwd] = {"port": port, "pid": proc.pid, "proc": proc, "cwd": cwd}

        # Wait for the relay to accept connections.
        info = self._harnesses[cwd]
        deadline = time.monotonic() + HARNESS_READY_TIMEOUT
        while time.monotonic() < deadline:
            if port_listening(info["port"]):
                return info["port"], "running", info["pid"]
            if not pid_alive(info["pid"]):
                self._log(f"[dispatcher] harness for {cwd} exited during startup")
                self._harnesses.pop(cwd, None)
                return None, "failed", info["pid"]
            time.sleep(0.1)
        self._log(f"[dispatcher] harness for {cwd} did not come up on port {info['port']}")
        return info["port"], "starting", info["pid"]

    def stop(self, cwd):
        cwd = os.path.expanduser(cwd)
        info = self._harnesses.pop(cwd, None)
        if info is None:
            return False
        if pid_alive(info["pid"]):
            self._log(f"[dispatcher] stopping harness for {cwd} (pid {info['pid']})")
            try:
                os.kill(info["pid"], signal.SIGTERM)
            except OSError:
                pass
            # reap
            try:
                info["proc"].wait(timeout=3)
            except Exception:
                try:
                    os.kill(info["pid"], signal.SIGKILL)
                except OSError:
                    pass
        return True

    def status(self, cwd):
        cwd = os.path.expanduser(cwd)
        info = self._harnesses.get(cwd)
        if info is None:
            return None, "absent", 0
        return info["port"], self._status(info), info["pid"]

    def list_all(self):
        out = []
        for cwd, info in list(self._harnesses.items()):
            out.append({"cwd": cwd, "port": info["port"],
                        "status": self._status(info), "pid": info["pid"]})
        return out

    def stop_all(self):
        for cwd in list(self._harnesses.keys()):
            self.stop(cwd)


# ── JSONL server ─────────────────────────────────────────────────────────


def handle_command(disp, cmd):
    """Return a JSON-serializable response object, or None (no response)."""
    t = cmd.get("type")
    cwd = cmd.get("cwd", "")
    if t == "ping":
        return {"type": "pong"}
    if t == "harness_request":
        port, status, pid = disp.request(cwd)
        return {"type": "harness_info", "cwd": cwd, "port": port or 0,
                "status": status, "pid": pid}
    if t == "harness_stop":
        stopped = disp.stop(cwd)
        return {"type": "ack", "cmd": "harness_stop", "cwd": cwd, "stopped": stopped}
    if t == "harness_status":
        port, status, pid = disp.status(cwd)
        return {"type": "harness_info", "cwd": cwd, "port": port or 0,
                "status": status, "pid": pid}
    if t == "harness_list":
        return {"type": "harness_list", "entries": disp.list_all()}
    if t == "path_validate":
        p = cmd.get("path", "")
        expanded = os.path.expanduser(p)
        exists = os.path.isdir(expanded)
        return {"type": "path_valid", "path": p, "exists": exists}
    return {"type": "error", "message": f"unknown command {t!r}"}


def main():
    ap = argparse.ArgumentParser(description="PI harness dispatcher")
    ap.add_argument("--port", type=int, default=DEFAULT_PORT)
    ap.add_argument("--bind", default=DEFAULT_BIND)
    args = ap.parse_args()

    disp = Dispatcher()
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((args.bind, args.port))
    server.listen(8)
    server.settimeout(1.0)
    print(f"[dispatcher] Listening on {args.bind}:{args.port}")
    print(f"[dispatcher] relay script: {RELAY_SCRIPT}")
    print(f"[dispatcher] manages per-project persistent harnesses")

    running = True

    def stop_all_signal(sig, frame):
        nonlocal running
        print(f"\n[dispatcher] signal {sig}, stopping all harnesses and exiting")
        running = False
        server.close()

    signal.signal(signal.SIGINT, stop_all_signal)
    signal.signal(signal.SIGTERM, stop_all_signal)

    # Per-client read buffers.
    clients = {}  # sock -> bytearray

    try:
        while running:
            rlist = list(clients.keys()) + [server]
            try:
                readable, _, _ = select.select(rlist, [], [], 0.5)
            except (select.error, OSError) as e:
                if getattr(e, "errno", None) == errno.EINTR:
                    continue
                break

            # Accept new clients.
            if server in readable:
                try:
                    conn, addr = server.accept()
                    print(f"[dispatcher] client from {addr[0]}:{addr[1]}")
                    conn.settimeout(1.0)
                    clients[conn] = bytearray()
                except OSError:
                    pass

            # Serve existing clients.
            for sock in list(clients.keys()):
                if sock not in readable:
                    continue
                try:
                    data = sock.recv(4096)
                except (ConnectionResetError, BrokenPipeError, OSError):
                    data = b""
                if not data:
                    try:
                        sock.close()
                    except OSError:
                        pass
                    clients.pop(sock, None)
                    continue
                buf = clients[sock]
                buf.extend(data)
                while b"\n" in buf:
                    nl = buf.index(b"\n")
                    line = bytes(buf[:nl])
                    del buf[:nl + 1]
                    try:
                        cmd = json.loads(line.decode("utf-8", "replace").strip())
                    except json.JSONDecodeError:
                        continue
                    try:
                        resp = handle_command(disp, cmd)
                    except Exception as e:
                        resp = {"type": "error", "message": str(e)}
                    if resp is not None:
                        try:
                            sock.sendall((json.dumps(resp) + "\n").encode("utf-8"))
                        except OSError:
                            pass
    finally:
        disp.stop_all()
        for s in list(clients.keys()):
            try:
                s.close()
            except OSError:
                pass
    print("[dispatcher] stopped")


if __name__ == "__main__":
    main()
