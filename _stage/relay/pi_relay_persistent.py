#!/usr/bin/env python3
"""Experimental persistent-PI relay for the "multi-harness" feasibility test.

Unlike pi_relay.py (which spawns a fresh PI per client and kills it on
disconnect), this relay spawns PI ONCE and keeps it warm across many client
connections. Used to verify whether `pi --mode rpc` preserves an active
session across client reconnect — the key risk for the multi-harness design.

Usage:  python3 pi_relay_persistent.py --port 9901 --cwd /path/to/project
"""
import argparse, errno, json, os, pty, select, signal, socket, sys, re

DEFAULT_CMD = "pi --mode rpc -c"

_ANSI = re.compile(rb"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07|\x1b[=>]")

def strip_ansi(data: bytes) -> bytes:
    return _ANSI.sub(b"", data)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=9901)
    ap.add_argument("--cwd", default=None)
    ap.add_argument("--pi-cmd", default=DEFAULT_CMD)
    args = ap.parse_args()

    pi_cmd = args.pi_cmd.split()
    cwd = args.cwd or os.getcwd()
    print(f"[persist-relay] PI command: {' '.join(pi_cmd)}  cwd={cwd}")
    print(f"[persist-relay] Listening on 127.0.0.1:{args.port} (PI stays warm across reconnects)")

    # Spawn PI ONCE into a PTY.
    master_fd, slave_fd = pty.openpty()
    pid = os.fork()
    if pid == 0:
        os.setsid()
        os.dup2(slave_fd, 0); os.dup2(slave_fd, 1); os.dup2(slave_fd, 2)
        os.close(master_fd); os.close(slave_fd)
        os.chdir(cwd)
        os.execvp(pi_cmd[0], pi_cmd)
        os._exit(127)
    os.close(slave_fd)
    print(f"[persist-relay] PI child PID: {pid}")

    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(("127.0.0.1", args.port))
    server.listen(1)
    server.settimeout(1.0)

    running = True
    def stop(sig, frame):
        nonlocal running; running = False; server.close()
    signal.signal(signal.SIGINT, stop); signal.signal(signal.SIGTERM, stop)

    client_no = 0
    while running:
        try:
            conn, addr = server.accept()
        except socket.timeout:
            # While idle, drain any stray PI stdout and discard (keep PI alive).
            try:
                r, _, _ = select.select([master_fd], [], [], 0)
                if r:
                    os.read(master_fd, 4096)
            except OSError:
                pass
            continue
        except OSError:
            break

        client_no += 1
        print(f"[persist-relay] client #{client_no} from {addr[0]}:{addr[1]}")
        try:
            while running:
                try:
                    r, _, _ = select.select([master_fd, conn], [], [], 0.5)
                except (select.error, OSError) as e:
                    if getattr(e, "errno", None) == errno.EINTR: continue
                    break
                if master_fd in r:
                    try:
                        data = os.read(master_fd, 4096)
                    except OSError as e:
                        if e.errno in (errno.EIO, errno.EBADF):
                            print("[persist-relay] PI exited"); running = False; break
                        if e.errno != errno.EAGAIN: raise
                        data = b""
                    if data:
                        cleaned = strip_ansi(data)
                        if cleaned:
                            try: conn.sendall(cleaned)
                            except (BrokenPipeError, OSError): break
                if conn in r:
                    try:
                        data = conn.recv(4096)
                    except (ConnectionResetError, BrokenPipeError):
                        break
                    if not data:
                        print(f"[persist-relay] client #{client_no} disconnected (PI kept alive)")
                        break
                    try: os.write(master_fd, data)
                    except OSError as e:
                        if e.errno == errno.EIO:
                            print("[persist-relay] PI exited during write"); running = False; break
                        raise
        except Exception as e:
            print(f"[persist-relay] error: {e}")
        finally:
            try: conn.close()
            except Exception: pass
            print(f"[persist-relay] client #{client_no} closed; looping back to accept()")

    print("[persist-relay] shutting down, killing PI")
    try: os.kill(pid, signal.SIGTERM); os.waitpid(pid, 0)
    except Exception: pass

if __name__ == "__main__":
    main()
