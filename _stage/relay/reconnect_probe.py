#!/usr/bin/env python3
"""Probe v2: writes results to /tmp/probe_result.json incrementally so we get
partial data even if the process is OOM-killed."""
import json, socket, time, os

HOST, PORT, CWD = "127.0.0.1", 9901, "/Users/olegkolokolov/Projects/PIAssistent"
RESULT = "/tmp/probe_result.json"

def save(d):
    with open(RESULT, "w") as f:
        json.dump(d, f, indent=2, default=str)

def conn():
    s = socket.socket(); s.settimeout(15); s.connect((HOST, PORT)); return s
def send(s, o): s.sendall((json.dumps(o) + "\n").encode())

def get_state(s, req_id):
    send(s, {"id": req_id, "type": "get_state"})
    s.settimeout(10); buf = b""; t0 = time.time()
    while time.time() - t0 < 12:
        try:
            d = s.recv(8192)
            if not d: break
            buf += d
        except socket.timeout: break
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            try:
                o = json.loads(line.decode("utf-8", "replace"))
                if o.get("type") == "response" and o.get("command") == "get_state":
                    return o
            except Exception: pass
    return None

def drain(s, seconds=6.0):
    s.settimeout(0.3); t0 = time.time(); n = 0
    while time.time() - t0 < seconds:
        try:
            d = s.recv(8192)
            if d: n += len(d)
            else: break
        except socket.timeout: break
    return n

res = {"phase1_sessionFile": None, "phase2_sessionFile": None,
       "phase2_followup_sessionFile": None, "verdict": None}
save(res)

# phase 1
c = conn()
send(c, {"type":"init","cwd":CWD})
st = get_state(c, "st1")
res["phase1_sessionFile"] = (st or {}).get("data", {}).get("sessionFile")
send(c, {"id":"p1","type":"prompt","message":"Remember the word BANANA. Reply OK."})
drain(c, 6.0)
c.close(); save(res)
time.sleep(1.5)

# phase 2
c = conn()
send(c, {"type":"init","cwd":CWD})
st2 = get_state(c, "st2")
res["phase2_sessionFile"] = (st2 or {}).get("data", {}).get("sessionFile")
save(res)
send(c, {"id":"f1","type":"follow_up","message":"What was the secret word?"})
drain(c, 6.0)
st3 = get_state(c, "st3")
res["phase2_followup_sessionFile"] = (st3 or {}).get("data", {}).get("sessionFile")
c.close()

s1, s2, s3 = res["phase1_sessionFile"], res["phase2_sessionFile"], res["phase2_followup_sessionFile"]
res["verdict"] = "PRESERVED" if (s1 and s2 and s1 == s2) else "NOT_PRESERVED"
save(res)
print(json.dumps(res, indent=2, default=str))
