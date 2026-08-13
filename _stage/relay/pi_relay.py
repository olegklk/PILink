#!/usr/bin/env python3
"""
PI RPC Pseudo-Terminal Relay — bridges a TCP connection to `pi --mode rpc`
through a PTY so the agent thinks it's connected to a real terminal.

Usage:
    python3 pi_relay.py [--port PORT] [--pi-cmd CMD] [--persistent] [--cwd DIR]

Defaults:
    port:       9900
    pi-cmd:     pi --mode rpc -c
    persistent: off (one PI per client, killed on disconnect — original behaviour)

Why PTY? The PI agent checks isatty() on stdin before activating RPC JSONL mode.
Plain pipes (subprocess.PIPE) → PI doesn't process commands → silent hang.
PTY = PI sees a terminal → RPC activates immediately.

Protocol: JSONL over TCP (LF-delimited). One TCP client at a time.

Persistent mode (--persistent):
    PI is spawned ONCE (with --cwd) and kept warm across client disconnects.
    When a client disconnects the relay returns to accept() instead of killing
    PI, so switching back to this project reconnects to the same live session
    (verified: `get_state.sessionFile` is stable across reconnect). Requires
    --cwd so the harness has a fixed working directory.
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
                lines = fh.readlines()

            # Strip whitespace
            lines = [l.strip() for l in lines if l.strip()]

            meta = json.loads(lines[0]) if lines else {}

            # Extract name: sessionName if set, else derive from timestamp/id
            name = meta.get('sessionName', '')

            # Find first user prompt preview + accumulate cost + extract last step context size
            preview = ''
            total_cost = 0.0
            last_tokens = 0
            for line in lines[1:]:
                try:
                    event = json.loads(line)
                    # User messages come as {"type":"message","message":{"role":"user","content":"..."}}
                    if event.get('type') == 'message':
                        msg = event.get('message', {})
                        if isinstance(msg, dict):
                            # Accumulate cost from assistant messages + track last step context size
                            if msg.get('role') == 'assistant':
                                usage = msg.get('usage', {})
                                if isinstance(usage, dict):
                                    cost_block = usage.get('cost', {})
                                    if isinstance(cost_block, dict):
                                        total_cost += cost_block.get('total', 0) or 0
                                    # last_tokens = context size of the last step
                                    # = input tokens (including cache) for this assistant turn
                                    input_tok = usage.get('input', 0) or 0
                                    cache_read = usage.get('cacheRead', 0) or 0
                                    cache_write = usage.get('cacheWrite', 0) or 0
                                    step_total = input_tok + cache_read + cache_write
                                    if step_total > 0:
                                        last_tokens = step_total

                            # Extract first user prompt preview
                            if not preview and msg.get('role') == 'user':
                                content = msg.get('content', '')
                                if isinstance(content, str) and content:
                                    preview = content[:200]
                                elif isinstance(content, list):
                                    texts = [b.get('text', '') for b in content
                                             if isinstance(b, dict) and b.get('type') == 'text']
                                    joined = ''.join(texts)
                                    if joined:
                                        preview = joined[:200]
                    # Also handle legacy {"type":"prompt","message":"..."}
                    elif event.get('type') == 'prompt':
                        msg = event.get('message', '')
                        if msg and not preview:
                            preview = msg[:200]
                except:
                    continue

            # Fallback name: use preview if no sessionName (truncate to 40 for label only)
            if not name:
                if preview:
                    name = preview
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
                "total_cost": round(total_cost, 4),  # Cumulative cost in USD for this session
                "last_tokens": last_tokens,  # Tokens from last assistant message (context size)
            })
        except Exception:
            continue

    msg = json.dumps({"type": "init_sessions", "entries": entries}, ensure_ascii=False) + '\n'
    try:
        sock.sendall(msg.encode())
        print(f"[relay] Sent {len(entries)} session entries for {session_dir_name}")
    except BlockingIOError:
        # Should not happen when socket is in blocking mode (see persistent
        # mode caller), but log explicitly so we can diagnose if it does.
        print(f"[relay] ERROR: sendall(\"init_sessions\") raised BlockingIOError — "
              f"client send buffer full? {len(entries)} entries for {session_dir_name}")
        raise


def read_session_messages(filepath, req_id=''):
    """
    Read a PI session .jsonl file and return a JSON response with messages,
    mimicking the format of get_messages RPC response.
    """
    messages = []
    # Log file info before reading
    file_size = None
    try:
        file_size = os.path.getsize(filepath)
    except OSError:
        pass
    print(f"[relay] session_messages: file='{filepath}' size={file_size} req_id='{req_id}'", flush=True)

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
                        toolName = msg.get('toolName', '')
                        # Keep content as-is: string or array of content blocks.
                        # The Rust client now splits array blocks by type
                        # (text, thinking, toolCall) into separate rendered
                        # messages — flattening here would drop thinking blocks.
                        if role and content is not None:
                            entry = {'role': role, 'content': content}
                            if toolName:
                                entry['toolName'] = toolName
                            messages.append(entry)
                except json.JSONDecodeError:
                    continue
    except Exception as e:
        print(f"[relay] session_messages: ERROR reading file '{filepath}': {e}", flush=True)
        # Return empty messages with error info
        return json.dumps({
            'type': 'response',
            'command': 'get_messages',
            'id': req_id,
            'data': {'messages': [], 'error': str(e)},
            'success': False
        })

    print(f"[relay] session_messages: returning {len(messages)} messages for '{filepath}'", flush=True)
    return json.dumps({
        'type': 'response',
        'command': 'get_messages',
        'id': req_id,
        'data': {'messages': messages},
        'success': True
    }, ensure_ascii=False, check_circular=False)


# ── PI process + bridge primitives ───────────────────────────────────────
#
# The relay is split into three reusable pieces so the same code serves both
# the original "one PI per client" model and the persistent "one warm PI,
# many clients" model:
#
#   _spawn_pi                  — fork+exec PI into a PTY (once or per client)
#   _flush_leftover_and_scan   — forward the post-init handshake to PI and
#                                 send the session history to the client
#   _bridge_loop               — select() loop bridging PTY ↔ socket until
#                                 the client disconnects or PI exits. NEVER
#                                 kills PI; returns whether PI is still alive.


def _spawn_pi(pty_master, pty_slave_fd, pi_cmd_parts, pi_cwd=None):
    """Fork PI into the PTY slave. Parent side: closes slave, puts the PTY
    master into raw non-blocking mode. Returns the PI child pid.

    The child chdir()s into `pi_cwd` (expanding ~), makes the PTY its
    controlling terminal, then exec()s `pi --mode rpc`. """
    pid = os.fork()
    if pid == 0:
        # ── Child: run PI with PTY slave as stdin/stdout/stderr ──
        os.close(pty_master)
        os.setsid()  # new session so PTY becomes controlling terminal

        if pi_cwd:
            expanded_cwd = os.path.expanduser(pi_cwd)
            try:
                os.chdir(expanded_cwd)
                print(f"[relay] cwd: {expanded_cwd}")
            except OSError as e:
                print(f"[relay] Warning: cannot chdir to {expanded_cwd} "
                      f"(from '{pi_cwd}'): {e}", file=sys.stderr)

        try:
            fcntl.ioctl(pty_slave_fd, termios.TIOCSCTTY, 0)
        except (OSError, termios.error):
            pass

        os.dup2(pty_slave_fd, 0)
        os.dup2(pty_slave_fd, 1)
        os.dup2(pty_slave_fd, 2)
        if pty_slave_fd > 2:
            os.close(pty_slave_fd)

        try:
            os.execvp(pi_cmd_parts[0], pi_cmd_parts)
        except FileNotFoundError:
            os._exit(127)
        except Exception:
            os._exit(1)

    # ── Parent ──
    os.close(pty_slave_fd)
    set_pty_raw(pty_master)
    set_window_size(pty_master, rows=48, cols=200)
    flags = fcntl.fcntl(pty_master, fcntl.F_GETFL)
    fcntl.fcntl(pty_master, fcntl.F_SETFL, flags | os.O_NONBLOCK)
    print(f"[relay] PI child PID: {pid}")
    return pid


def _flush_leftover_and_scan(pty_master, sock, init_leftover, pi_cwd):
    """Forward the post-init handshake bytes (already-read RPC commands that
    arrived in the same TCP segment as `init`) to PI's stdin, then scan the
    session directory and send the history to the client.

    Returns True if the init flush completed within the deadline, False if it
    timed out (remaining bytes dropped). PI is given ~6s to start its event
    loop before we flush.
    
    IMPORTANT: Order of operations:
    1. Send init_sessions FIRST (so client receives it before any PI responses)
    2. Intercept session_messages from init_leftover and send response
    3. Flush remaining commands (init handshake) to PI
    """
    import time as _time
    
    # Step 1: Send init_sessions FIRST
    if pi_cwd:
        try:
            scan_and_send_sessions(sock, pi_cwd)
        except Exception as e:
            print(f"[relay] Session scan failed: {e}")
    
    # Step 2: Parse init_leftover for relay-intercepted commands
    # Split into lines and process each
    lines = init_leftover.split(b'\n')
    forward_lines = []
    for line in lines:
        if not line.strip():
            continue
        try:
            cmd = json.loads(line)
            if cmd.get('type') == 'session_messages':
                # Handle locally — read session file and respond
                file_path = cmd.get('file', '')
                req_id = cmd.get('id', '')
                print(f"[relay] intercepting session_messages from init_leftover: file='{file_path}' id='{req_id}'", flush=True)
                response = read_session_messages(file_path, req_id)
                response_bytes = (response + '\n').encode('utf-8')
                sock.setblocking(True)
                try:
                    sock.sendall(response_bytes)
                finally:
                    sock.setblocking(False)
                print(f"[relay] session_messages: response sent ({len(response_bytes)} bytes)", flush=True)
                continue  # skip — don't forward to PI
            elif cmd.get('type') == 'refresh_sessions':
                # Handle locally — rescan session dir
                req_id = cmd.get('id', '')
                print(f"[relay] refresh_sessions from init_leftover (id={req_id}) — rescanning", flush=True)
                if pi_cwd:
                    try:
                        sock.setblocking(True)
                        scan_and_send_sessions(sock, pi_cwd)
                    finally:
                        sock.setblocking(False)
                continue  # skip — don't forward to PI
        except (json.JSONDecodeError, UnicodeDecodeError):
            pass
        # Not a relay command — forward to PI
        forward_lines.append(line)
    
    # Step 3: Flush remaining commands (init handshake) to PI
    init_leftover = b'\n'.join(forward_lines)
    if init_leftover:
        init_leftover += b'\n'
    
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
            if e.errno == errno.EAGAIN:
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


def _bridge_loop(pty_master, sock, pid, pi_cwd=None):
    """Select-loop bridging PTY master ↔ socket. Returns when the TCP client
    disconnects or PI exits. Returns True if PI is still alive afterwards.

    Handles relay-local commands (session_messages → read session file) inline;
    everything else is forwarded to PI. This function NEVER kills PI — the
    caller decides that based on the returned `child_alive` flag."""
    pty_buf = bytearray()
    sock_buf = bytearray()
    child_alive = True

    try:
        while True:
            read_fds = [pty_master, sock]
            try:
                readable, _, _ = select.select(read_fds, [], [], 0.5)
            except (select.error, OSError) as e:
                if getattr(e, 'errno', None) == errno.EINTR:
                    continue
                break

            # ── socket → PTY master (TCP client → PI stdin) ──
            # Process socket FIRST so relay-intercepted commands (session_messages)
            # send their response before any PI responses are forwarded.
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
                                if cmd.get('type') == 'refresh_sessions':
                                    # Client requests a fresh session list —
                                    # rescan the session dir and send init_sessions.
                                    req_id = cmd.get('id', '')
                                    print(f"[relay] refresh_sessions request (id={req_id}) — rescanning", flush=True)
                                    if pi_cwd:
                                        try:
                                            sock.setblocking(True)
                                            scan_and_send_sessions(sock, pi_cwd)
                                        finally:
                                            sock.setblocking(False)
                                    else:
                                        # No cwd — send empty list
                                        msg = json.dumps({"type": "init_sessions", "entries": []}) + '\n'
                                        sock.setblocking(True)
                                        try:
                                            sock.sendall(msg.encode())
                                        finally:
                                            sock.setblocking(False)
                                    continue  # skip — don't forward to PI
                                if cmd.get('type') == 'session_messages':
                                    # Handle locally — read session file and respond
                                    file_path = cmd.get('file', '')
                                    req_id = cmd.get('id', '')
                                    print(f"[relay] intercepting session_messages: file='{file_path}' id='{req_id}'", flush=True)
                                    response = read_session_messages(file_path, req_id)
                                    response_bytes = (response + '\n').encode('utf-8')
                                    # The socket is in non-blocking mode (set by
                                    # the caller after the init handshake).
                                    # sendall() on a non-blocking socket raises
                                    # BlockingIOError when the send buffer is
                                    # full — for large session responses (>128KB
                                    # on macOS) this truncates the response and
                                    # kills the bridge loop.  Switch to blocking
                                    # mode for the send, then restore.
                                    sock.setblocking(True)
                                    try:
                                        sock.sendall(response_bytes)
                                    finally:
                                        sock.setblocking(False)
                                    print(f"[relay] session_messages: response sent ({len(response_bytes)} bytes)", flush=True)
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
                        if sock_buf:
                            print(f"[relay] TCP client disconnected with {len(sock_buf)} bytes unprocessed in sock_buf")
                        else:
                            print("[relay] TCP client disconnected")
                        break
                except (ConnectionResetError, BrokenPipeError):
                    print(f"[relay] TCP connection reset (sock_buf={len(sock_buf)} bytes)")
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
                            except OSError as e:
                                if e.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
                                    # Non-blocking socket buffer is full — skip this
                                    # chunk rather than killing the connection. The
                                    # client will miss this output but stay connected.
                                    pass
                                else:
                                    # BrokenPipeError or real error — exit bridge loop
                                    break
                    else:
                        print("[relay] PTY master EOF — PI exited", flush=True)
                        child_alive = False
                        break
                except OSError as e:
                    if e.errno in (errno.EIO, errno.EBADF):
                        print("[relay] PTY closed (PI exited)", flush=True)
                        child_alive = False
                        break
                    elif e.errno != errno.EAGAIN:
                        raise
    except Exception as e:
        print(f"[relay] Error: {e}")
    return child_alive


def _reap_pi(pid, child_alive):
    """Terminate and reap the PI child. Used when shutting down a harness."""
    if child_alive:
        try:
            os.kill(pid, signal.SIGTERM)
            os.waitpid(pid, 0)
        except Exception:
            pass
    else:
        try:
            os.waitpid(pid, 0)
        except ChildProcessError:
            pass


def relay_with_pty(pty_master, pty_slave_fd, sock, pi_cmd_parts, pi_cwd=None):
    """
    Original (non-persistent) mode: read init from the client, fork PI with
    that cwd, bridge, then kill PI when the client disconnects. One PI per
    client. Kept for backward compatibility (default behaviour).
    """
    # ── Init phase: read cwd/pi_cmd from client before forking PI ──
    client_cwd, client_cmd, init_leftover = read_init_message(sock)
    if client_cwd:
        pi_cwd = client_cwd
    if client_cmd:
        pi_cmd_parts = client_cmd.split()
        print(f"[relay] Using client PI command: {' '.join(pi_cmd_parts)}")

    pid = _spawn_pi(pty_master, pty_slave_fd, pi_cmd_parts, pi_cwd)
    # scan_and_send_sessions() uses sendall() — must run in blocking mode.
    # Switch to non-blocking only after the init handshake completes.
    sock.setblocking(True)
    _flush_leftover_and_scan(pty_master, sock, init_leftover, pi_cwd)
    sock.setblocking(False)
    child_alive = _bridge_loop(pty_master, sock, pid, pi_cwd)
    _reap_pi(pid, child_alive)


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


def _drain_pty(pty_master):
    """Discard any pending PI stdout so a warm PI doesn't block on a full PTY
    buffer while no client is connected. Returns False if PI has exited."""
    try:
        r, _, _ = select.select([pty_master], [], [], 0)
        if r:
            os.read(pty_master, 4096)
        return True
    except OSError as e:
        if e.errno in (errno.EIO, errno.EBADF):
            print("[relay] PTY closed while idle — PI exited")
            return False
        return True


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
    parser.add_argument("--persistent", action="store_true",
                        help="Keep one warm PI across client disconnects "
                             "(requires --cwd); the original one-PI-per-client "
                             "model is the default when this is off")
    args = parser.parse_args()

    if args.persistent and not args.cwd:
        parser.error("--persistent requires --cwd (the harness needs a fixed "
                     "working directory)")

    pi_cmd = args.pi_cmd.split()
    print(f"[relay] PI command: {' '.join(pi_cmd)}")
    if args.cwd:
        print(f"[relay] Working dir: {args.cwd}")
    mode = "persistent (warm PI across reconnects)" if args.persistent \
        else "one PI per client"
    print(f"[relay] Listening on {args.bind}:{args.port} — mode: {mode}")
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

    # ── Persistent mode: spawn PI once, reuse across clients ──────────────
    if args.persistent:
        master_fd, slave_fd = pty.openpty()
        pid = _spawn_pi(master_fd, slave_fd, pi_cmd, args.cwd)
        client_no = 0
        try:
            while running:
                try:
                    conn, addr = server.accept()
                except socket.timeout:
                    # No client — drain stray PI stdout so PI never blocks.
                    if not _drain_pty(master_fd):
                        print("[relay] PI exited while idle; shutting down")
                        running = False
                    continue
                except OSError:
                    break

                client_no += 1
                print(f"[relay] Connection #{client_no} from {addr[0]}:{addr[1]}")
                try:
                    # Read the client's init (for session-scan cwd only — PI is
                    # already running with --cwd, so the init line is NOT forwarded).
                    client_cwd, client_cmd, init_leftover = read_init_message(conn)
                    if client_cwd and args.cwd and client_cwd != args.cwd:
                        print(f"[relay] Warning: client cwd {client_cwd!r} differs "
                              f"from harness cwd {args.cwd!r}; scanning harness cwd")
                    scan_cwd = args.cwd or client_cwd
                    # scan_and_send_sessions() uses sendall() which must not
                    # run on a non-blocking socket — it would raise
                    # BlockingIOError (silently swallowed) if the client's TCP
                    # receive buffer is full, leaving the client stuck on
                    # "Loading session…".  Use blocking mode for the init
                    # handshake, then switch to non-blocking for bridge_loop.
                    conn.setblocking(True)
                    _flush_leftover_and_scan(master_fd, conn, init_leftover, scan_cwd)
                    conn.setblocking(False)
                    child_alive = _bridge_loop(master_fd, conn, pid, scan_cwd)
                    if child_alive:
                        print(f"[relay] Connection #{client_no} closed; PI kept warm")
                    else:
                        print("[relay] PI exited during connection; shutting down")
                        running = False
                except Exception as e:
                    print(f"[relay] Error: {e}")
                    import traceback
                    traceback.print_exc()
                finally:
                    try:
                        conn.close()
                    except Exception:
                        pass
        finally:
            _reap_pi(pid, True)
            try:
                os.close(master_fd)
            except OSError:
                pass
        print("[relay] Server stopped")
        return

    # ── Default mode: one PI per client (original behaviour) ──────────────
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
