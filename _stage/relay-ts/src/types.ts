// Protocol types for PI Link relay
// Matches what the Rust PiRpcClient sends/expects over TCP JSONL

// ── Dispatcher control plane (app → dispatcher on port 9900) ──

export type DispatcherCommand =
  | { type: "harness_request"; cwd: string }
  | { type: "harness_stop"; cwd: string }
  | { type: "harness_status"; cwd: string }
  | { type: "harness_list" }
  | { type: "path_validate"; path: string }
  | { type: "project_dirs" }
  | { type: "ping" };

export type DispatcherResponse =
  | { type: "harness_info"; cwd: string; port: number; status: HarnessStatus; pid: number }
  | { type: "harness_list"; entries: HarnessEntry[] }
  | { type: "path_valid"; path: string; exists: boolean }
  | { type: "project_dirs"; dirs: string[] }
  | { type: "ack"; cmd: string; cwd?: string }
  | { type: "pong" }
  | { type: "error"; message: string };

export type HarnessStatus = "running" | "starting" | "failed" | "stopped";

export interface HarnessEntry {
  cwd: string;
  port: number;
  status: HarnessStatus;
  pid: number;
}

// ── RPC protocol (app → harness on dynamic port) ──
// These are the commands the Rust app sends to the relay.
// Most are forwarded to PI agent; some are relay-local.

export type RpcCommand = {
  id?: string;
  type: string;
  [key: string]: unknown;
};

// Relay-local commands (handled by relay, not forwarded to PI)
export const RELAY_LOCAL_COMMANDS = new Set([
  "init",              // init{cwd} — spawn PI for this project
  "session_messages",  // session_messages{file} — read session .jsonl
  "refresh_sessions",  // refresh_sessions — re-scan session directory
]);

// ── PI RPC events (harness → app) ──
// These are streamed from PI agent and forwarded to the Rust app.
// We pass them through as-is from the SDK's event stream.
