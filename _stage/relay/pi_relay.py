#!/usr/bin/env python3
"""
PI RPC Pseudo-Terminal Relay — bridges a TCP connection to `pi --mode rpc`
through a PTY so the agent thinks it's connected to a real terminal.

Usage:
    python3 pi_relay.py [--port PORT] [--pi-cmd CMD]

Defaults:
    port:    9900
    pi-cmd:  pi --mode rpc --no-session

Why PTY? The PI agent checks isatty() on stdin before activating RPC JSONL mode.
Plain pipes (subprocess.PIPE) → PI doesn't process commands → silent hang.
PTY = PI sees a terminal → RPC activates immediately.

Protocol: JSONL over TCP (LF-delimited). One TCP client at a time.
"""

import sys
import os
import json
import socket
import select
import signal
import argparse
import pty
import termios
import struct
import fcntl
import errno

DEFAULT_CMD = "pi --mode rpc -c"


def set_pty_raw(fd):
    """Put PTY master in raw mode (no line editing, no echo)."""
    try:
        attr = termios.tcgetattr(fd)
        # Raw mode: disable all input/output processing
        attr[0] = 0  # iflag
        attr[1] = 0  # oflag
        attr[2] = termios.CS8 | termios.CREAD | termios.CLOCAL  # cflag
        attr[3] = 0  # lflag (no echo, no canonical, no signals)
        attr[4] = termios.NCCS  # ispeed
        attr[5] = termios.B9600  # ospeed
        attr[6][termios.VMIN] = 1
        attr[6][termios.VTIME] = 0
        termios.tcsetattr(fd, termios.TCSANOW, attr)
    except (termios.error, OSError):
        pass  # some fds may not be settable


def set_window_size(fd, rows=24, cols=200):
    """Set pseudo terminal size (some programs behave differently with tiny sizes)."""
    try:
        fcntl.ioctl(fd, termios.TIOCSWINSZ,
                     struct.pack("HHHH", rows, cols, 0, 0))
    except (OSError, termios.error):
        pass


def read_init_message(sock, timeout=3.0):
    """
    Read an optional JSON init message from the TCP client before PI starts.
    
    The client may send additional RPC commands (e.g. get_available_models,
    get_state) in the same TCP segment immediately after the init message.
    These arrive in `leftover` and must be forwarded to PI's stdin after fork.
    
    Returns (cwd, pi_cmd_override, leftover) or (None, None, b'') on timeout/error.
    """
    sock.settimeout(timeout)
    buf = b''
    try:
        while b'\n' not in buf:
            data = sock.recv(4096)
            if not data:
                return None, None, b''
            buf += data
        # Extract the first line (the init message)
        idx = buf.index(b'\n')
        line = buf[:idx].strip()
        leftover = buf[idx+1:]  # everything after init — additional RPC commands
        if line:
            obj = json.loads(line)
            if obj.get('type') == 'init':
                cwd = obj.get('cwd')
                cmd = obj.get('pi_cmd')
                print(f"[relay] Init from client: cwd={cwd}, pi_cmd={cmd}")
                if leftover:
                    print(f"[relay] Buffered {len(leftover)} bytes of following RPC data")
                return cwd, cmd, leftover
    except Exception as e:
        print(f"[relay] No init message from client ({e}), using defaults")
    finally:
        sock.settimeout(None)  # restore blocking
    return None, None, b''


def session_dir_for(cwd):
    """
    Compute PI's session directory name from a project path.
    PI encodes paths as: '--' + path-segments-joined-by-'-' + '--'
    e.g. /Users/oleg/Projects/PIAssistent → --Users-oleg-Projects-PIAssistent--
    """
    parts = [p for p in cwd.split('/') if p]
    return '--' + '-'.join(parts) + '--'


def scan_and_send_sessions(sock, cwd):
    """
    Scan PI's session directory for the given project path and send
    a JSON list of recent sessions to the TCP client.
    
    Each session .jsonl file has a first line with metadata:
    {"type":"session","id":"...","timestamp":"...","cwd":"...","sessionName":"..."}
    
    Sessions are sorted newest-first by filename (ISO timestamp).
    """
    import glob as _glob
    home = os.path.expanduser('~')
    session_dir_name = session_dir_for(cwd)
    session_dir = os.path.join(home, '.pi', 'agent', 'sessions', session_dir_name)
    
    if not os.path.isdir(session_dir):
        # No sessions yet for this project — send empty list
        msg = json.dumps({"type": "init_sessions", "entries": []}, ensure_ascii=False) + '\n'
        sock.sendall(msg.encode())
        print(f"[relay] No session dir for project: {session_dir}")
        return
    
    files = sorted(
        _glob.glob(os.path.join(session_dir, '*.jsonl')),
        key=os.path.getmtime,
        reverse=True,
    )
    
    entries = []
    for f in files[:30]:  # cap at 30 sessions
        try:
            with open(f, 'r') as fh:
                # Read first few lines to get metadata + first user prompt
                lines = []
                for _ in range(20):  # max 20 lines to find first user message
                    line = fh.readline()
                    if not line:
                        break
                    lines.append(line.strip())

            meta = json.loads(lines[0]) if lines else {}
            
            # Extract name: sessionName if set, else derive from timestamp/id
            name = meta.get('sessionName', '')
            
            # Find first user prompt preview
            preview = ''
            for line in lines[1:]:
                try:
                    event = json.loads(line)
                    # User messages come as {"type":"message","message":{"role":"user","content":"..."}}
                    if event.get('type') == 'message':
                        msg = event.get('message', {})
                        if isinstance(msg, dict) and msg.get('role') == 'user':
                            content = msg.get('content', '')
                            if isinstance(content, str) and content:
                                preview = content[:60]
                                break
                            elif isinstance(content, list):
                                # Concatenate text blocks
                                texts = [b.get('text', '') for b in content
                                         if isinstance(b, dict) and b.get('type') == 'text']
                                joined = ''.join(texts)
                                if joined:
                                    preview = joined[:60]
                                    break
                    # Also handle legacy {"type":"prompt","message":"..."}
                    elif event.get('type') == 'prompt':
                        msg = event.get('message', '')
                        if msg:
                            preview = msg[:60]
                            break
                except:
                    continue
            
            # Fallback name: use preview if no sessionName
            if not name:
                if preview:
                    name = preview[:40] + ('…' if len(preview) > 40 else '')
                else:
                    # Use session ID suffix (short) as last fallback
                    session_id = meta.get('id', '')
                    if session_id:
                        name = session_id[:8]
            
            entries.append({
                "id": meta.get('id', os.path.basename(f)),
                "name": name,
                "preview": preview,
                "timestamp": meta.get('timestamp', ''),
                "file": f,  # Full path for session_messages command
            })
        except Exception:
            continue
    
    msg = json.dumps({"type": "init_sessions", "entries": entries}, ensure_ascii=False) + '\n'
    sock.sendall(msg.encode())
    print(f"[relay] Sent {len(entries)} session entries for {session_dir_name}")


def read_session_messages(filepath, req_id=''):
    """
    Read a PI session .jsonl file and return a JSON response with messages,
    mimicking the format of get_messages RPC response.
    """
    messages = []
    try:
        with open(filepath, 'r', encoding='utf-8') as f:
            for line in f:
                line = line.strip()
                if not line:
                    continue
                try:
                    obj = json.loads(line)
                    obj_type = obj.get('type', '')
                    # Convert PI session entries to message format
                    if obj_type == 'message':
                        msg = obj.get('message', {})
                        role = msg.get('role', '')
                        content = msg.get('content', '')
                        if role and content is not None:
                            messages.append({
                                'role': role,
                                'content': content
                            })
                except json.JSONDecodeError:
                    continue
    except Exception as e:
        # Return empty messages with error info
        return json.dumps({
            'type': 'response',
            'command': 'get_messages',
            'id': req_id,
            'data': {'messages': [], 'error': str(e)},
            'success': False
        })
    
    return json.dumps({
        'type': 'response',
        'command': 'get_messages',
        'id': req_id,
        'data': {'messages': messages},
        'success': True
    }, ensure_ascii=False, check_circular=False)


def relay_with_pty(pty_master, pty_slave_fd, sock, pi_cmd_parts, pi_cwd=None):
    """
    Fork PI into a PTY slave, relay between TCP socket ↔ PTY master.

    Data flow:
      TCP client → socket → pty_master → pi stdin
      pi stdout → pty_master → socket → TCP client
    """
    # ── Init phase: read cwd/pi_cmd from client before forking PI ──
    # The client may send the init message (with cwd) and then immediately
    # send RPC commands (get_available_models, etc.) in the same TCP segment.
    # `init_leftover` holds those bytes and will be piped to PI stdin after fork.
    client_cwd, client_cmd, init_leftover = read_init_message(sock)
    if client_cwd:
        pi_cwd = client_cwd
    if client_cmd:
        pi_cmd_parts = client_cmd.split()
        print(f"[relay] Using client PI command: {' '.join(pi_cmd_parts)}")

    # Fork the child
    pid = os.fork()

    if pid == 0:
        # ── Child process: run PI with PTY slave as stdin/stdout/stderr ──
        os.close(pty_master)

        # Create a new session so PTY becomes our controlling terminal
        os.setsid()

        # Change working directory if specified
        # Note: paths from the client may contain '~' (tilde shorthand for $HOME),
        # which os.chdir() does not expand — we must expand it explicitly.
        if pi_cwd:
            expanded_cwd = os.path.expanduser(pi_cwd)
            try:
                os.chdir(expanded_cwd)
                print(f"[relay] cwd: {expanded_cwd}")
            except OSError as e:
                print(f"[relay] Warning: cannot chdir to {expanded_cwd} (from '{pi_cwd}'): {e}", file=sys.stderr)

        # Set PTY slave as controlling terminal
        try:
            fcntl.ioctl(pty_slave_fd, termios.TIOCSCTTY, 0)
        except (OSError, termios.error):
            pass

        # Redirect stdin/stdout/stderr to PTY slave
        os.dup2(pty_slave_fd, 0)
        os.dup2(pty_slave_fd, 1)
        os.dup2(pty_slave_fd, 2)

        if pty_slave_fd > 2:
            os.close(pty_slave_fd)

        # Execute PI
        try:
            os.execvp(pi_cmd_parts[0], pi_cmd_parts)
        except FileNotFoundError:
            os._exit(127)
        except Exception:
            os._exit(1)
    else:
        # ── Parent: relay between socket and PTY master ──
        os.close(pty_slave_fd)

        # Set PTY master to raw mode
        set_pty_raw(pty_master)
        set_window_size(pty_master, rows=48, cols=200)

        # Non-blocking mode for PTY master
        flags = fcntl.fcntl(pty_master, fcntl.F_GETFL)
        fcntl.fcntl(pty_master, fcntl.F_SETFL, flags | os.O_NONBLOCK)

        # Non-blocking socket
        sock.setblocking(False)

        print(f"[relay] PI child PID: {pid}")

        # ── Flush any leftover RPC commands that arrived with the init message ──
        # The client sends init + handshake commands in the same TCP segment.
        # We extracted init above; now forward the rest to PI's stdin via PTY.
        # Give PI a moment to start up (it needs ~1-2s to init its event loop).
        import time as _time
        _flush_deadline = _time.monotonic() + 6.0
        while init_leftover:
            try:
                written = os.write(pty_master, init_leftover)
                init_leftover = init_leftover[written:]
            except BlockingIOError:
                if _time.monotonic() > _flush_deadline:
                    print("[relay] Timeout flushing init leftover; dropping remaining bytes")
                    break
                _time.sleep(0.1)
            except OSError as e:
                import errno as _errno
                if e.errno == _errno.EAGAIN:
                    if _time.monotonic() > _flush_deadline:
                        print("[relay] Timeout flushing init leftover; dropping remaining bytes")
                        break
                    _time.sleep(0.1)
                else:
                    print(f"[relay] Error flushing init leftover: {e}")
                    init_leftover = b''
                    break
        if not init_leftover:
            print("[relay] Init handshake flushed to PI")

        # ── Scan session history and send to client ──
        if pi_cwd:
            try:
                scan_and_send_sessions(sock, pi_cwd)
            except Exception as e:
                print(f"[relay] Session scan failed: {e}")

        pty_buf = bytearray()
        sock_buf = bytearray()
        child_alive = True

        try:
            while True:
                # Build fd set for select
                read_fds = [pty_master, sock]

                try:
                    readable, _, _ = select.select(read_fds, [], [], 0.5)
                except (select.error, OSError) as e:
                    if getattr(e, 'errno', None) == errno.EINTR:
                        continue
                    break

                # ── PTY master → socket (PI stdout → TCP client) ──
                if pty_master in readable:
                    try:
                        data = os.read(pty_master, 4096)
                        if data:
                            cleaned = strip_ansi(data)
                            if cleaned:
                                try:
                                    sock.sendall(cleaned)
                                except (BrokenPipeError, OSError):
                                    break
                        else:
                            print("[relay] PTY master EOF — PI exited")
                            child_alive = False
                            break
                    except OSError as e:
                        if e.errno in (errno.EIO, errno.EBADF):
                            print("[relay] PTY closed (PI exited)")
                            child_alive = False
                            break
                        elif e.errno != errno.EAGAIN:
                            raise

                # ── socket → PTY master (TCP client → PI stdin) ──
                if sock in readable:
                    try:
                        data = sock.recv(4096)
                        if data:
                            sock_buf.extend(data)
                            # Check for relay-handled commands before forwarding to PI
                            # Look for complete lines (newline-separated)
                            while b'\n' in sock_buf:
                                line_end = sock_buf.index(b'\n') + 1
                                line = sock_buf[:line_end]
                                sock_buf = sock_buf[line_end:]
                                
                                # Check if this is a relay-handled command
                                try:
                                    cmd = json.loads(line.strip())
                                    if cmd.get('type') == 'session_messages':
                                        # Handle locally — read session file and respond
                                        file_path = cmd.get('file', '')
                                        req_id = cmd.get('id', '')
                                        response = read_session_messages(file_path, req_id)
                                        sock.sendall((response + '\n').encode('utf-8'))
                                        continue  # skip — don't forward to PI
                                except (json.JSONDecodeError, UnicodeDecodeError):
                                    pass
                                
                                # Not a relay command — forward to PI
                                try:
                                    os.write(pty_master, line)
                                except OSError as e:
                                    if e.errno == errno.EIO:
                                        print("[relay] PTY write failed — PI may have exited")
                                        child_alive = False
                                        break
                                    raise
                                
                                # Also forward any remaining buffer
                                if sock_buf:
                                    try:
                                        os.write(pty_master, bytes(sock_buf))
                                    except OSError as e:
                                        if e.errno == errno.EIO:
                                            print("[relay] PTY write failed")
                                            child_alive = False
                                            break
                                        raise
                                    sock_buf.clear()
                            
                            if not child_alive:
                                break
                        else:
                            print("[relay] TCP client disconnected")
                            break
                    except (ConnectionResetError, BrokenPipeError):
                        print("[relay] TCP connection reset")
                        break

        except Exception as e:
            print(f"[relay] Error: {e}")
        finally:
            # Kill PI child if still alive
            if child_alive:
                try:
                    os.kill(pid, signal.SIGTERM)
                    os.waitpid(pid, 0)
                except Exception:
                    pass

            # Reap child if PI exited on its own
            if not child_alive:
                try:
                    os.waitpid(pid, 0)
                except ChildProcessError:
                    pass


def strip_ansi(data: bytes) -> bytes:
    """Strip ANSI escape sequences from byte data.
    Keeps normal printable bytes and LF.
    Removes: ESC[...X, ESC]...ST, etc.
    """
    out = bytearray()
    i = 0
    while i < len(data):
        b = data[i]
        if b == 0x1b:  # ESC
            # CSI sequence: ESC [ ... letter
            if i + 1 < len(data) and data[i + 1] == ord('['):
                # Skip ESC [ and all params until a letter
                i += 2
                while i < len(data):
                    if data[i] < 0x20 or (0x40 <= data[i] <= 0x7e):
                        i += 1  # skip the final letter
                        break
                    i += 1
                continue
            # OSC sequence: ESC ] ... ST  (ST = ESC \ or BEL)
            elif i + 1 < len(data) and data[i + 1] == ord(']'):
                i += 2
                while i < len(data):
                    if data[i] == 0x07:  # BEL
                        i += 1
                        break
                    if data[i] == 0x1b and i + 1 < len(data) and data[i + 1] == ord('\\'):
                        i += 2
                        break
                    i += 1
                continue
            # Other ESC sequences — skip 2 bytes
            i += 2
            continue
        elif b == 0x08:  # Backspace — skip and also remove previous byte from out
            if out:
                out.pop()
            i += 1
            continue
        elif b == 0x0d:  # CR — skip (we use LF only)
            i += 1
            continue
        else:
            out.append(b)
            i += 1
    return bytes(out)


def main():
    parser = argparse.ArgumentParser(description="PI RPC Pseudo-Terminal Relay")
    parser.add_argument("--port", type=int, default=9900,
                        help="TCP listen port (default: 9900)")
    parser.add_argument("--pi-cmd", default=DEFAULT_CMD,
                        help=f"Command to start PI RPC (default: '{DEFAULT_CMD}')")
    parser.add_argument("--cwd", default=None,
                        help="Working directory for PI (default: current dir)")
    parser.add_argument("--bind", default="0.0.0.0",
                        help="Bind address (default: 0.0.0.0)")
    parser.add_argument("--debug", action="store_true",
                        help="Print all data flowing through relay to stderr")
    args = parser.parse_args()

    pi_cmd = args.pi_cmd.split()
    print(f"[relay] PI command: {' '.join(pi_cmd)}")
    if args.cwd:
        print(f"[relay] Working dir: {args.cwd}")
    print(f"[relay] Listening on {args.bind}:{args.port} (PTY mode)")
    print(f"[relay] Connect TCP client → PTY → PI JSONL RPC")

    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((args.bind, args.port))
    server.listen(1)
    server.settimeout(1.0)

    running = True

    def handle_signal(sig, frame):
        nonlocal running
        print(f"\n[relay] Signal {sig}, shutting down")
        running = False
        server.close()

    signal.signal(signal.SIGINT, handle_signal)
    signal.signal(signal.SIGTERM, handle_signal)

    while running:
        try:
            conn, addr = server.accept()
        except socket.timeout:
            continue
        except OSError:
            break

        print(f"[relay] Connection from {addr[0]}:{addr[1]}")

        # Create PTY pair
        master_fd, slave_fd = pty.openpty()

        try:
            relay_with_pty(master_fd, slave_fd, conn, pi_cmd, args.cwd)
        except Exception as e:
            print(f"[relay] Error: {e}")
            import traceback
            traceback.print_exc()
        finally:
            conn.close()
            try:
                os.close(master_fd)
            except OSError:
                pass
            print("[relay] Connection closed")

    print("[relay] Server stopped")


if __name__ == "__main__":
    main()
