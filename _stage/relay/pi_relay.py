#!/usr/bin/env python3
"""
PI RPC TCP Relay — bridges a TCP connection to `pi --mode rpc` stdin/stdout.

Usage:
    python3 pi_relay.py [--port PORT] [--pi-cmd CMD]

Defaults:
    port:    9900
    pi-cmd:  pi --mode rpc --no-session

The relay accepts one TCP connection at a time. Data from TCP → pi stdin,
data from pi stdout → TCP. When either side closes, the other is terminated.
"""

import sys
import socket
import subprocess
import threading
import argparse
import signal


def relay(sock, proc):
    """Bridge TCP socket ↔ pi subprocess stdio."""
    done = threading.Event()

    def tcp_to_pi():
        """TCP client → pi stdin."""
        try:
            while not done.is_set():
                data = sock.recv(4096)
                if not data:
                    break
                proc.stdin.write(data)
                proc.stdin.flush()
        except (BrokenPipeError, OSError):
            pass
        finally:
            done.set()
            try:
                proc.stdin.close()
            except Exception:
                pass

    def pi_to_tcp():
        """pi stdout → TCP client."""
        try:
            while not done.is_set():
                data = proc.stdout.read(4096)
                if not data:
                    break
                sock.sendall(data)
        except (BrokenPipeError, OSError):
            pass
        finally:
            done.set()

    t1 = threading.Thread(target=tcp_to_pi, daemon=True)
    t2 = threading.Thread(target=pi_to_tcp, daemon=True)
    t1.start()
    t2.start()

    # Wait for either direction to finish
    t1.join()
    t2.join()


def main():
    parser = argparse.ArgumentParser(description="PI RPC TCP Relay")
    parser.add_argument("--port", type=int, default=9900,
                        help="TCP listen port (default: 9900)")
    parser.add_argument("--pi-cmd", default="pi --mode rpc --no-session",
                        help="Command to start PI RPC (default: 'pi --mode rpc --no-session')")
    parser.add_argument("--bind", default="0.0.0.0",
                        help="Bind address (default: 0.0.0.0)")
    args = parser.parse_args()

    pi_cmd = args.pi_cmd.split()
    print(f"[relay] Starting PI: {' '.join(pi_cmd)}")
    print(f"[relay] Listening on {args.bind}:{args.port}")

    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((args.bind, args.port))
    server.listen(1)

    def handle_sigint(sig, frame):
        print("\n[relay] Shutting down")
        server.close()
        sys.exit(0)

    signal.signal(signal.SIGINT, handle_sigint)
    signal.signal(signal.SIGTERM, handle_sigint)

    while True:
        try:
            conn, addr = server.accept()
        except OSError:
            break
        print(f"[relay] Connection from {addr[0]}:{addr[1]}")

        proc = subprocess.Popen(
            pi_cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            bufsize=0,
        )

        try:
            relay(conn, proc)
        except Exception as e:
            print(f"[relay] Error: {e}")
        finally:
            conn.close()
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
            print("[relay] Connection closed")


if __name__ == "__main__":
    main()
