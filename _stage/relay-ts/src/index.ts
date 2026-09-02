#!/usr/bin/env bun
// PI Link Relay (TypeScript) — replaces pi_relay.py + pi_dispatcher.py
//
// Architecture:
//   - Dispatcher TCP server on port 9900 (control plane)
//   - Per-project Harness instances (each: AgentSession + TCP server on dynamic port)
//   - Rust app connects to dispatcher for control, then to harness for RPC
//
// Usage:
//   bun run src/index.ts [--port 9900] [--bind 0.0.0.0]
//
// Drop-in replacement for:
//   python3 pi_dispatcher.py --port 9900

import * as net from "node:net";
import * as fs from "node:fs";
import * as path from "node:path";
import * as os from "node:os";
import * as dgram from "node:dgram";
import { spawn, type ChildProcess } from "node:child_process";
import Bonjour from "bonjour-service";
import { Harness, type HarnessInfo } from "./harness.js";
import type { DispatcherCommand, DispatcherResponse } from "./types.js";

// ── CLI args ──

const args = process.argv.slice(2);
function getArg(name: string, defaultVal: string): string {
  const idx = args.indexOf(`--${name}`);
  return idx !== -1 && args[idx + 1] ? args[idx + 1] : defaultVal;
}

const PORT = parseInt(getArg("port", "9900"), 10);
const BIND = getArg("bind", "0.0.0.0");

// Reverse UDP discovery: the app broadcasts PILINK_DISCOVERY_REQ on this port;
// we reply with PILINK_DISPATCHER <port> so the app learns our reachable IP
// (from the reply source) without hardcoding it.
const DISCOVERY_PORT = parseInt(getArg("discovery-port", "4900"), 10);
const REQ_MAGIC = "PILINK_DISCOVERY_REQ";
const REP_MAGIC = "PILINK_DISPATCHER";

// ── PI agent sessions directory (for project_dirs discovery) ──

const PI_AGENT_SESSIONS_DIR = path.join(
  os.homedir(),
  ".pi",
  "agent",
  "sessions",
);

// ── Dispatcher state ──

const harnesses = new Map<string, Harness>();

function sanitizeCwd(cwd: string): string {
  return "--" + cwd.split("/").filter(Boolean).join("-") + "--";
}

// ── Dispatcher TCP server ──

const server = net.createServer((socket) => {
  let buffer = "";

  socket.on("data", async (chunk) => {
    buffer += chunk.toString("utf8");

    while (true) {
      const nlIndex = buffer.indexOf("\n");
      if (nlIndex === -1) break;

      const line = buffer.slice(0, nlIndex).trim();
      buffer = buffer.slice(nlIndex + 1);
      if (line.length === 0) continue;

      try {
        const cmd = JSON.parse(line) as DispatcherCommand;
        const response = await handleDispatcherCommand(cmd);
        socket.write(JSON.stringify(response) + "\n");
      } catch (err) {
        const errResp: DispatcherResponse = {
          type: "error",
          message: `Parse error: ${err}`,
        };
        socket.write(JSON.stringify(errResp) + "\n");
      }
    }
  });

  socket.on("error", (err) => {
    console.error(`[dispatcher] Client error: ${err.message}`);
  });
});

async function handleDispatcherCommand(cmd: DispatcherCommand): Promise<DispatcherResponse> {
  switch (cmd.type) {
    case "harness_request": {
      const cwd = normalizeCwd(cmd.cwd);
      let harness = harnesses.get(cwd);

      if (harness && harness.status === "running") {
        console.log(`[dispatcher] harness_request: ${cwd} → port ${harness.port} (existing)`);
        return harnessToInfo(harness);
      }

      // Stop failed/stopped harness before recreating
      if (harness) {
        await harness.stop();
        harnesses.delete(cwd);
      }

      // Create new harness
      console.log(`[dispatcher] harness_request: ${cwd} → spawning...`);
      harness = new Harness(cwd);

      try {
        const port = await harness.start();
        harnesses.set(cwd, harness);
        console.log(`[dispatcher] harness spawned: ${cwd} → port ${port}`);
        return harnessToInfo(harness);
      } catch (err) {
        console.error(`[dispatcher] harness spawn failed:`, err);
        return { type: "error", message: `Failed to spawn harness: ${err}` };
      }
    }

    case "harness_stop": {
      const cwd = normalizeCwd(cmd.cwd);
      const harness = harnesses.get(cwd);
      if (harness) {
        await harness.stop();
        harnesses.delete(cwd);
        console.log(`[dispatcher] harness stopped: ${cwd}`);
        return { type: "ack", cmd: "harness_stop", cwd };
      }
      return { type: "ack", cmd: "harness_stop", cwd };
    }

    case "harness_status": {
      const cwd = normalizeCwd(cmd.cwd);
      const harness = harnesses.get(cwd);
      if (harness) {
        return harnessToInfo(harness);
      }
      return { type: "error", message: `No harness for ${cwd}` };
    }

    case "harness_list": {
      const entries = Array.from(harnesses.values()).map((h) => ({
        cwd: h.cwd,
        port: h.port,
        status: h.status,
        pid: h.pid,
      }));
      return { type: "harness_list", entries };
    }

    case "path_validate": {
      const expanded = cmd.path.replace(/^~/, os.homedir());
      const exists = fs.existsSync(expanded) && fs.statSync(expanded).isDirectory();
      return { type: "path_valid", path: cmd.path, exists };
    }

    case "project_dirs": {
      const dirs = scanProjectDirs();
      return { type: "project_dirs", dirs };
    }

    case "ping":
      return { type: "pong" };

    default:
      return { type: "error", message: `Unknown command: ${(cmd as Record<string, unknown>).type}` };
  }
}

function harnessToInfo(h: Harness): DispatcherResponse {
  return {
    type: "harness_info",
    cwd: h.cwd,
    port: h.port,
    status: h.status,
    pid: h.pid,
  };
}

function normalizeCwd(cwd: string): string {
  return cwd.replace(/^~/, os.homedir());
}

function scanProjectDirs(): string[] {
  try {
    if (!fs.existsSync(PI_AGENT_SESSIONS_DIR)) return [];

    // Sessions are in subdirectories named by sanitized cwd:
    //   --Users-olegkolokolov-Projects-PIAssistent--/
    // Each subdir contains .jsonl files with a header line:
    //   {"type":"session","cwd":"/Users/olegkolokolov/Projects/PIAssistent",...}
    const entries = fs.readdirSync(PI_AGENT_SESSIONS_DIR, { withFileTypes: true });
    const cwdSet = new Set<string>();

    for (const entry of entries) {
      if (!entry.isDirectory()) continue;

      const subdir = path.join(PI_AGENT_SESSIONS_DIR, entry.name);
      const jsonlFiles = fs.readdirSync(subdir).filter((f) => f.endsWith(".jsonl"));
      if (jsonlFiles.length === 0) continue;

      // Read the most recent session file header for cwd
      const sorted = jsonlFiles.sort().reverse();
      for (const file of sorted) {
        try {
          const content = fs.readFileSync(path.join(subdir, file), "utf8");
          const firstLine = content.split("\n")[0];
          if (firstLine) {
            const header = JSON.parse(firstLine);
            if (header.cwd) {
              cwdSet.add(header.cwd);
              break;
            }
          }
        } catch {
          // skip malformed files
        }
      }
    }

    // Sort by recency (most recent first) — use cwd directory mtime
    const dirMtimes: Array<{ dir: string; mtime: number }> = [];
    for (const dir of cwdSet) {
      try {
        const stat = fs.statSync(dir);
        dirMtimes.push({ dir, mtime: stat.mtimeMs });
      } catch {
        dirMtimes.push({ dir, mtime: 0 });
      }
    }

    return dirMtimes
      .sort((a, b) => b.mtime - a.mtime)
      .map((d) => d.dir);
  } catch (err) {
    console.error(`[dispatcher] scanProjectDirs error:`, err);
    return [];
  }
}

// ── Shutdown ──

async function shutdown(signal: string): Promise<void> {
  console.log(`\n[dispatcher] ${signal} received, shutting down...`);

  stopMdnsAdvertising();
  try {
    udpDiscovery?.close();
  } catch {
    // best-effort
  }

  // Stop all harnesses
  const stops = Array.from(harnesses.values()).map((h) => h.stop());
  await Promise.all(stops);
  harnesses.clear();

  server.close();
  console.log(`[dispatcher] All harnesses stopped. Goodbye.`);
  process.exit(0);
}

process.on("SIGINT", () => shutdown("SIGINT"));
process.on("SIGTERM", () => shutdown("SIGTERM"));

// ── mDNS advertisement (_pilink._tcp) ──

let mdnsAdvert: ChildProcess | undefined;
let bonjour: Bonjour | undefined;

// Advertise _pilink._tcp so the Anbernic app can auto-discover this dispatcher
// over mDNS/Bonjour — no need to hardcode this Mac's IP in the app.
//
// On macOS we register via the system Bonjour daemon (`dns-sd`). Raw mDNS
// responders (bonjour-service) don't answer QUERIES from remote hosts on macOS,
// because mDNSResponder owns port 5353; only the native registration is
// resolvable from the device. On non-macOS we fall back to bonjour-service,
// which works where no system daemon holds 5353.
function startMdnsAdvertising(port: number): void {
  if (process.platform === "darwin") {
    const child = spawn(
      "/usr/bin/dns-sd",
      ["-R", "PI Link Dispatcher", "_pilink._tcp", "local", String(port)],
      { stdio: "ignore" },
    );
    child.on("error", (err) =>
      console.error(`  mDNS: dns-sd failed to start: ${err.message}`),
    );
    mdnsAdvert = child;
    console.log(`  mDNS: advertising _pilink._tcp via dns-sd (port ${port}) ✓`);
    return;
  }

  try {
    bonjour = new Bonjour();
    bonjour.publish({ name: "PI Link Dispatcher", type: "pilink", port, probe: false });
    console.log(`  mDNS: advertising _pilink._tcp via bonjour-service (port ${port}) ✓`);
  } catch (err) {
    console.error(`  mDNS: failed to advertise: ${err}`);
  }
}

function stopMdnsAdvertising(): void {
  if (process.platform === "darwin") {
    mdnsAdvert?.kill();
  } else {
    try {
      bonjour?.unpublishAll();
      bonjour?.destroy();
    } catch {
      // best-effort: don't block shutdown on mDNS teardown
    }
  }
}

// ── Reverse UDP discovery listener ──

let udpDiscovery: dgram.Socket | undefined;

function startUdpDiscovery(): void {
  const udp = dgram.createSocket("udp4");
  udp.on("error", (err) => {
    console.error(`[discovery] UDP error: ${err.message}`);
  });
  udp.on("message", (msg, rinfo) => {
    if (msg.toString().trim() === REQ_MAGIC) {
      const reply = Buffer.from(`${REP_MAGIC} ${PORT}`);
      udp.send(reply, rinfo.port, rinfo.address, () => {});
    }
  });
  udpDiscovery = udp;
  udp.bind(DISCOVERY_PORT, BIND, () => {
    console.log(`[discovery] reverse-UDP listener on ${BIND}:${DISCOVERY_PORT} ✓`);
  });
}

// ── Start ──

server.listen(PORT, BIND, () => {
  console.log(`╔══════════════════════════════════════════════════╗`);
  console.log(`║  PI Link Relay (TypeScript SDK)                  ║`);
  console.log(`║  Dispatcher: ${BIND}:${PORT}                        ║`);
  console.log(`║  PID: ${process.pid}                                  ║`);
  console.log(`╚══════════════════════════════════════════════════╝`);
  console.log(``);
  console.log(`  Replaces: pi_dispatcher.py + pi_relay.py`);
  console.log(`  SDK: @earendil-works/pi-coding-agent (in-process)`);
  console.log(`  No PTY, no subprocess, no BlockingIOError ✓`);
  console.log(``);

  startMdnsAdvertising(PORT);
  startUdpDiscovery();
});
