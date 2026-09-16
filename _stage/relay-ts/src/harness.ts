// Harness — per-project AgentSession + TCP server
// Replaces pi_relay.py --persistent

import * as net from "node:net";
import * as fs from "node:fs";
import * as path from "node:path";
import {
  createAgentSession,
  SessionManager,
  ModelRuntime,
  type AgentSession,
} from "@earendil-works/pi-coding-agent";
import type { ThinkingLevel } from "@earendil-works/pi-ai";
import type { RpcCommand } from "./types.js";
import { createExtensionUIContext, type HarnessExtensionUI, type RpcExtensionUIResponse } from "./extension_ui.js";

const PI_AGENT_SESSIONS_DIR = path.join(
  process.env.HOME ?? "/root",
  ".pi",
  "agent",
  "sessions",
);

export interface HarnessInfo {
  cwd: string;
  port: number;
  status: "starting" | "running" | "failed" | "stopped";
  pid: number;
}

export class Harness {
  cwd: string;
  port = 0;
  status: "starting" | "running" | "failed" | "stopped" = "starting";
  pid = process.pid;

  private server: net.Server;
  private session: AgentSession | null = null;
  private extensionUI: HarnessExtensionUI | null = null;
  private modelRuntime: ModelRuntime | null = null;
  private clientSocket: net.Socket | null = null;
  private readBuffer = "";

  constructor(cwd: string) {
    this.cwd = cwd;
    this.server = net.createServer((socket) => this.onClientConnect(socket));
  }

  async start(): Promise<number> {
    return new Promise((resolve, reject) => {
      // Bind to 0.0.0.0 so the harness is accessible from Anbernic over the network.
      // (127.0.0.1 would only work for local Mac testing.)
      this.server.listen(0, "0.0.0.0", async () => {
        const addr = this.server.address() as net.AddressInfo;
        this.port = addr.port;
        this.status = "running";

        // Initialize AgentSession
        try {
          await this.createSession();
          console.log(`[harness] AgentSession ready for ${this.cwd} on port ${this.port}`);
        } catch (err) {
          console.error(`[harness] Failed to create AgentSession:`, err);
          this.status = "failed";
        }

        resolve(this.port);
      });
      this.server.on("error", reject);
    });
  }

  /**
   * Create a fresh AgentSession (new session file) and wire it up:
   * subscribe to events, bind extension UI. Used by start() and new_session.
   */
  private async createSession(): Promise<void> {
    if (!this.modelRuntime) {
      this.modelRuntime = await ModelRuntime.create();
    }
    const result = await createAgentSession({
      cwd: this.cwd,
      sessionManager: SessionManager.create(this.cwd),
      modelRuntime: this.modelRuntime,
    });
    this.session = result.session;

    // Subscribe to all events and forward to TCP client
    this.session.subscribe((event) => {
      this.sendToClient(event);
    });

    // Bind extension UI context so extensions can ask the device client
    // for user interaction (select/confirm/input/editor dialogs).
    this.extensionUI = createExtensionUIContext((obj) => this.sendToClient(obj));
    await this.session.bindExtensions({
      uiContext: this.extensionUI,
      mode: "rpc",
    });
  }

  async stop(): Promise<void> {
    this.status = "stopped";
    this.extensionUI?.__cancelAll();
    this.clientSocket?.destroy();
    if (this.session) {
      this.session.abort();
      this.session.dispose();
      this.session = null;
    }
    return new Promise((resolve) => {
      this.server.close(() => resolve());
    });
  }

  getInfo(): HarnessInfo {
    return {
      cwd: this.cwd,
      port: this.port,
      status: this.status,
      pid: this.pid,
    };
  }

  // ── TCP client connection ──

  private onClientConnect(socket: net.Socket): void {
    // Kill previous client if any (one connection at a time, like pi_relay.py)
    if (this.clientSocket) {
      console.log(`[harness] Client disconnected (reconnect)`);
      this.clientSocket.destroy();
    }

    this.clientSocket = socket;
    this.readBuffer = "";

    socket.on("data", (chunk) => {
      this.readBuffer += chunk.toString("utf8");
      this.processBuffer();
    });

    socket.on("close", () => {
      console.log(`[harness] Client disconnected`);
      this.clientSocket = null;
      // Resolve any open dialogs so extensions don't deadlock.
      this.extensionUI?.__cancelAll();
      // In persistent mode, we keep the session alive
    });

    socket.on("error", (err) => {
      console.error(`[harness] Socket error:`, err.message);
      this.clientSocket = null;
    });
  }

  private processBuffer(): void {
    while (true) {
      const nlIndex = this.readBuffer.indexOf("\n");
      if (nlIndex === -1) break;

      const line = this.readBuffer.slice(0, nlIndex).trim();
      this.readBuffer = this.readBuffer.slice(nlIndex + 1);

      if (line.length === 0) continue;

      try {
        const parsed = JSON.parse(line) as Record<string, unknown>;

        // Extension UI responses resolve pending dialogs (handled before the
        // RpcCommand switch — they are not commands).
        if (parsed.type === "extension_ui_response") {
          const response = parsed as unknown as RpcExtensionUIResponse;
          const resolved = this.extensionUI?.__resolve(response) ?? false;
          if (!resolved) {
            console.warn(`[harness] extension_ui_response for unknown id: ${response.id}`);
          }
          continue;
        }

        const cmd = parsed as unknown as RpcCommand;
        console.log(`[harness] ← cmd: type=${cmd.type} id=${cmd.id ?? 'none'}`);
        this.handleCommand(cmd).catch((err) => {
          console.error(`[harness] handleCommand(${cmd.type}) error:`, err);
        });
      } catch (err) {
        console.error(`[harness] JSON parse error:`, err);
      }
    }
  }

  // ── Command handling ──

  private async handleCommand(cmd: RpcCommand): Promise<void> {
    const id = cmd.id;

    switch (cmd.type) {
      // ── Relay-local commands ──
      case "init":
        // Already initialized in start(). Send init_sessions + acknowledge.
        this.sendInitSessions();
        this.sendResponse({ type: "response", command: "init", success: true }, id);
        break;

      case "session_messages":
        await this.handleSessionMessages(cmd, id);
        break;

      case "refresh_sessions":
        this.sendInitSessions();
        this.sendResponse({ type: "response", command: "refresh_sessions", success: true }, id);
        break;

      // ── PI RPC commands (forward to AgentSession) ──
      case "get_state":
        this.handleGetState(id);
        break;

      case "get_available_models":
        await this.handleGetAvailableModels(id);
        break;

      case "get_session_stats":
        this.handleGetSessionStats(id);
        break;

      case "prompt":
        await this.handlePrompt(cmd, id);
        break;

      case "follow_up":
        await this.handleFollowUp(cmd, id);
        break;

      case "steer":
        await this.handleSteer(cmd, id);
        break;

      case "set_model":
        await this.handleSetModel(cmd, id);
        break;

      case "cycle_model":
        await this.handleCycleModel(id);
        break;

      case "cycle_thinking_level":
        this.handleCycleThinkingLevel(id);
        break;

      case "set_thinking_level":
        this.handleSetThinkingLevel(cmd, id);
        break;

      case "get_available_thinking_levels":
        this.handleGetAvailableThinkingLevels(id);
        break;

      case "get_messages":
        this.handleGetMessages(id);
        break;

      case "abort":
        this.session?.abort();
        this.sendResponse({ type: "response", command: "abort", success: true }, id);
        break;

      case "new_session":
        await this.handleNewSession(id);
        break;

      case "switch_session":
        await this.handleSwitchSession(cmd, id);
        break;

      default:
        console.warn(`[harness] Unknown command: ${cmd.type}`);
        this.sendResponse({
          type: "response",
          command: cmd.type,
          success: false,
          error: `Unknown command: ${cmd.type}`,
        }, id);
    }
  }

  // ── PI RPC command handlers ──

  /**
   * Create a genuinely new PI session (fresh .jsonl file), mirroring pi's
   * rpc-mode `new_session`: abort the in-flight run, dispose the current
   * AgentSession, then create a new one. The current model/thinking level is
   * carried over so the new session starts with the same configuration.
   *
   * Without this, prompts intended for a "new session" would be appended to
   * the long-lived harness session (continuation/branch of the last session).
   */
  private async handleNewSession(id?: string): Promise<void> {
    try {
      const previousSessionFile = this.session?.sessionFile ?? null;
      const model = this.session?.model ?? undefined;
      const thinkingLevel = this.session?.thinkingLevel ?? undefined;

      // Tear down the old session: abort any in-flight run, drop stale dialogs.
      this.extensionUI?.__cancelAll();
      if (this.session) {
        try {
          await this.session.abort();
        } catch {
          // ignore — session may already be idle
        }
        this.session.dispose();
        this.session = null;
      }

      await this.createSession();

      // Restore the configuration the user had in the previous session.
      if (model) {
        try {
          await this.session!.setModel(model);
          if (thinkingLevel) this.session!.setThinkingLevel(thinkingLevel);
        } catch (err) {
          console.warn(`[harness] new_session: model restore failed:`, err);
        }
      }

      // TS keeps narrowing `this.session` to `null` from the teardown above,
      // even though createSession() reassigns it — assert the real type.
      const newSessionFile = (this.session as AgentSession | null)?.sessionFile ?? null;
      console.log(`[harness] new_session: previous=${previousSessionFile ?? "none"} new=${newSessionFile ?? "none"}`);
      this.sendResponse(
        {
          type: "response",
          command: "new_session",
          success: true,
          data: { cancelled: false, previousSessionFile, sessionFile: newSessionFile },
        },
        id,
      );
    } catch (err) {
      console.error(`[harness] new_session error:`, err);
      this.sendResponse({ type: "response", command: "new_session", success: false, error: String(err) }, id);
    }
  }

  /**
   * Switch PI to an existing session file (like /resume in CLI). Mirrors pi's
   * rpc-mode switch_session: open the file with SessionManager.open, replace
   * the current AgentSession, respond with {cancelled, sessionFile}.
   *
   * The client follows up with get_messages + get_session_stats, which now
   * return data for the loaded session.
   */
  private async handleSwitchSession(cmd: RpcCommand, id?: string): Promise<void> {
    const sessionPath = cmd.sessionPath as string | undefined;
    if (!sessionPath || !fs.existsSync(sessionPath)) {
      this.sendResponse(
        { type: "response", command: "switch_session", success: false, error: `Session file not found: ${sessionPath ?? "<none>"}` },
        id,
      );
      return;
    }

    try {
      const previousSessionFile = this.session?.sessionFile ?? null;

      // Tear down the old session: abort any in-flight run, drop stale dialogs.
      this.extensionUI?.__cancelAll();
      if (this.session) {
        try {
          await this.session.abort();
        } catch {
          // ignore — session may already be idle
        }
        this.session.dispose();
        this.session = null;
      }

      if (!this.modelRuntime) {
        this.modelRuntime = await ModelRuntime.create();
      }
      const sessionManager = SessionManager.open(sessionPath);
      const result = await createAgentSession({
        cwd: sessionManager.getCwd(),
        sessionManager,
        modelRuntime: this.modelRuntime,
      });
      this.session = result.session;
      this.session.subscribe((event) => {
        this.sendToClient(event);
      });
      this.extensionUI = createExtensionUIContext((obj) => this.sendToClient(obj));
      await this.session.bindExtensions({
        uiContext: this.extensionUI,
        mode: "rpc",
      });

      console.log(
        `[harness] switch_session: previous=${previousSessionFile ?? "none"} now=${sessionPath}`,
      );
      this.sendResponse(
        {
          type: "response",
          command: "switch_session",
          success: true,
          data: { cancelled: false, previousSessionFile, sessionFile: sessionPath },
        },
        id,
      );
    } catch (err) {
      console.error(`[harness] switch_session error:`, err);
      this.sendResponse({ type: "response", command: "switch_session", success: false, error: String(err) }, id);
    }
  }

  private handleGetState(id?: string): void {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "get_state", success: false, error: "No session" }, id);
      return;
    }

    const s = this.session;
    const data: Record<string, unknown> = {
      model: s.model ?? null,
      thinkingLevel: s.thinkingLevel ?? "off",
      isStreaming: s.isStreaming,
      isCompacting: s.isCompacting,
      steeringMode: "one-at-a-time",
      followUpMode: "one-at-a-time",
      sessionFile: s.sessionFile ?? null,
      sessionId: s.sessionId ?? null,
      autoCompactionEnabled: true,
      messageCount: s.messages.length,
      pendingMessageCount: 0,
    };

    this.sendResponse({ type: "response", command: "get_state", success: true, data }, id);
  }

  private async handleGetAvailableModels(id?: string): Promise<void> {
    if (!this.modelRuntime) {
      this.sendResponse({ type: "response", command: "get_available_models", success: false, error: "No model runtime" }, id);
      return;
    }

    try {
      const models = await this.modelRuntime.getAvailable();
      this.sendResponse({
        type: "response",
        command: "get_available_models",
        success: true,
        data: { models },
      }, id);
    } catch (err) {
      this.sendResponse({
        type: "response",
        command: "get_available_models",
        success: false,
        error: String(err),
      }, id);
    }
  }

  private handleGetSessionStats(id?: string): void {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "get_session_stats", success: false }, id);
      return;
    }

    // Compute stats from messages
    let inputTokens = 0, outputTokens = 0, cacheReadTokens = 0, cacheWriteTokens = 0;
    let totalCost = 0;

    for (const msg of this.session.messages) {
      const usage = (msg as { usage?: unknown }).usage as Record<string, number> | undefined;
      if (usage) {
        inputTokens += usage.input ?? 0;
        outputTokens += usage.output ?? 0;
        cacheReadTokens += usage.cacheRead ?? 0;
        cacheWriteTokens += usage.cacheWrite ?? 0;
        const cost = usage.cost as unknown as Record<string, number> | undefined;
        if (cost) {
          totalCost += cost.total ?? 0;
        }
      }
    }

    const totalTokens = inputTokens + outputTokens + cacheReadTokens + cacheWriteTokens;
    const contextWindow = this.session.model?.contextWindow ?? 200000;

    this.sendResponse({
      type: "response",
      command: "get_session_stats",
      success: true,
      data: {
        sessionFile: this.session.sessionFile ?? null,
        sessionId: this.session.sessionId ?? null,
        tokens: { input: inputTokens, output: outputTokens, cacheRead: cacheReadTokens, cacheWrite: cacheWriteTokens, total: totalTokens },
        cost: totalCost,
        contextUsage: { tokens: totalTokens, contextWindow, percent: Math.round((totalTokens / contextWindow) * 100) },
      },
    }, id);
  }

  private async handlePrompt(cmd: RpcCommand, id?: string): Promise<void> {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "prompt", success: false, error: "No session" }, id);
      return;
    }

    const message = cmd.message as string;
    const images = cmd.images as Array<Record<string, unknown>> | undefined;
    let streamingBehavior = cmd.streamingBehavior as string | undefined;

    // If the agent is still running, session.prompt() would throw
    // "Agent is already processing" and the message would be lost (the client
    // already got success:true). Queue it as a follow-up instead.
    if (!streamingBehavior && this.session.isStreaming) {
      console.log(`[harness] prompt while streaming — queueing as followUp`);
      streamingBehavior = "followUp";
    }

    try {
      // Acknowledge immediately
      this.sendResponse({ type: "response", command: "prompt", success: true }, id);

      // Send the prompt
      const opts: Record<string, unknown> = {};
      if (streamingBehavior) opts.streamingBehavior = streamingBehavior;
      if (images && images.length > 0) {
        opts.images = images.map((img) => ({
          type: "image",
          source: { type: "base64", mediaType: img.mimeType ?? "image/png", data: img.data },
        }));
      }

      await this.session.prompt(message, opts);
    } catch (err) {
      console.error(`[harness] prompt error:`, err);
    }
  }

  private async handleFollowUp(cmd: RpcCommand, id?: string): Promise<void> {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "follow_up", success: false, error: "No session" }, id);
      return;
    }

    this.sendResponse({ type: "response", command: "follow_up", success: true }, id);

    try {
      await this.session.followUp(cmd.message as string);
    } catch (err) {
      console.error(`[harness] follow_up error:`, err);
    }
  }

  private async handleSteer(cmd: RpcCommand, id?: string): Promise<void> {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "steer", success: false, error: "No session" }, id);
      return;
    }

    this.sendResponse({ type: "response", command: "steer", success: true }, id);

    try {
      await this.session.steer(cmd.message as string);
    } catch (err) {
      console.error(`[harness] steer error:`, err);
    }
  }

  private async handleSetModel(cmd: RpcCommand, id?: string): Promise<void> {
    if (!this.session || !this.modelRuntime) {
      this.sendResponse({ type: "response", command: "set_model", success: false, error: "No session" }, id);
      return;
    }

    try {
      const provider = cmd.provider as string;
      const modelId = cmd.modelId as string;

      // ModelRuntime implements Models — this is the correct lookup.
      // (The old code destructured a non-existent `getModel` export from
      // pi-ai, so every set_model failed with a TypeError.)
      const model = this.modelRuntime.getModel(provider, modelId);
      if (!model) {
        this.sendResponse({ type: "response", command: "set_model", success: false, error: `Model not found: ${provider}/${modelId}` }, id);
        return;
      }

      await this.session.setModel(model);
      this.sendResponse({ type: "response", command: "set_model", success: true, data: model }, id);
    } catch (err) {
      this.sendResponse({ type: "response", command: "set_model", success: false, error: String(err) }, id);
    }
  }

  private async handleCycleModel(id?: string): Promise<void> {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "cycle_model", success: false, error: "No session" }, id);
      return;
    }

    try {
      const result = await this.session.cycleModel();
      if (result) {
        this.sendResponse({ type: "response", command: "cycle_model", success: true, data: result }, id);
      } else {
        this.sendResponse({ type: "response", command: "cycle_model", success: true, data: null }, id);
      }
    } catch (err) {
      this.sendResponse({ type: "response", command: "cycle_model", success: false, error: String(err) }, id);
    }
  }

  private handleCycleThinkingLevel(id?: string): void {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "cycle_thinking_level", success: false, error: "No session" }, id);
      return;
    }

    const level = this.session.cycleThinkingLevel();
    this.sendResponse({
      type: "response",
      command: "cycle_thinking_level",
      success: true,
      data: level ? { level } : null,
    }, id);
  }

  private handleSetThinkingLevel(cmd: RpcCommand, id?: string): void {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "set_thinking_level", success: false, error: "No session" }, id);
      return;
    }

    this.session.setThinkingLevel(cmd.level as ThinkingLevel);
    this.sendResponse({ type: "response", command: "set_thinking_level", success: true }, id);
  }

  private async handleGetAvailableThinkingLevels(id?: string): Promise<void> {
    // Per-model thinking support is available via pi-ai's
    // getSupportedThinkingLevels(); fall back to the full ladder.
    const allLevels = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
    try {
      const model = this.session?.model;
      if (!model) throw new Error("No session/model");
      const { getSupportedThinkingLevels } = await import("@earendil-works/pi-ai");
      const levels = getSupportedThinkingLevels(model).map((l) => String(l));
      this.sendResponse({
        type: "response",
        command: "get_available_thinking_levels",
        success: true,
        data: { levels: levels.length > 0 ? levels : allLevels },
      }, id);
    } catch {
      this.sendResponse({
        type: "response",
        command: "get_available_thinking_levels",
        success: true,
        data: { levels: allLevels },
      }, id);
    }
  }

  private handleGetMessages(id?: string): void {
    if (!this.session) {
      this.sendResponse({ type: "response", command: "get_messages", success: false, error: "No session" }, id);
      return;
    }

    // Filter to actual messages (user, assistant, toolResult)
    const messages = this.session.messages.filter(
      (m) => m.role === "user" || m.role === "assistant" || m.role === "toolResult"
    );

    this.sendResponse({
      type: "response",
      command: "get_messages",
      success: true,
      data: { messages },
    }, id);
  }

  // ── Relay-local command handlers ──

  private async handleSessionMessages(cmd: RpcCommand, id?: string): Promise<void> {
    const filePath = cmd.file as string;

    try {
      if (!fs.existsSync(filePath)) {
        this.sendResponse({
          type: "response",
          command: "get_messages",
          success: true,
          data: { messages: [] },
        }, id);
        return;
      }

      // Read the session file and extract messages
      const content = fs.readFileSync(filePath, "utf8");
      const lines = content.split("\n").filter((l) => l.trim());
      const messages: unknown[] = [];

      for (const line of lines) {
        try {
          const entry = JSON.parse(line);
          if (entry.type === "message" && entry.message) {
            messages.push(entry.message);
          }
        } catch {
          // skip malformed lines
        }
      }

      this.sendResponse({
        type: "response",
        command: "get_messages",
        success: true,
        data: { messages },
      }, id);
    } catch (err) {
      console.error(`[harness] session_messages error:`, err);
      this.sendResponse({
        type: "response",
        command: "get_messages",
        success: true,
        data: { messages: [] },
      }, id);
    }
  }

  // ── Helpers ──

  private sendInitSessions(): void {
    // Scan PI agent sessions directory and send session entries.
    // Format must match what Rust PiRpcClient expects:
    // {id, name, preview, timestamp, file, total_cost, last_tokens}
    // 
    // IMPORTANT: Only scan sessions for THIS harness's cwd (this.cwd).
    // Sessions are stored in subdirectories named by sanitized cwd:
    //   ~/.pi/agent/sessions/--Users-olegkolokolov-Projects-PIAssistent--/
    try {
      if (!fs.existsSync(PI_AGENT_SESSIONS_DIR)) return;

      const entries: Array<{
        id: string;
        name: string;
        preview: string;
        timestamp: string;
        file: string;
        total_cost: number;
        last_tokens: number;
      }> = [];

      // Sanitize cwd to match directory naming convention
      const sanitizedCwd = "--" + this.cwd.split("/").filter(Boolean).join("-") + "--";
      const sessionDir = path.join(PI_AGENT_SESSIONS_DIR, sanitizedCwd);

      if (!fs.existsSync(sessionDir)) {
        console.log(`[harness] No session dir for project: ${sessionDir}`);
        this.sendToClient({ type: "init_sessions", entries: [] });
        return;
      }

      const jsonlFiles = fs.readdirSync(sessionDir)
        .filter((f) => f.endsWith(".jsonl"))
        .sort()
        .reverse(); // newest first

      for (const file of jsonlFiles.slice(0, 30)) { // cap at 30 like Python
          try {
            const filePath = path.join(sessionDir, file);
            const content = fs.readFileSync(filePath, "utf8");
            const lines = content.split("\n").filter((l) => l.trim());

            if (lines.length === 0) continue;

            const header = JSON.parse(lines[0]);
            if (header.type !== "session") continue;

            const id = header.id ?? path.basename(file, ".jsonl");
            const timestamp = header.timestamp ?? "";
            let name = header.sessionName ?? "";

            // Extract preview (first user message), total_cost, last_tokens
            let preview = "";
            let totalCost = 0;
            let lastTokens = 0;

            for (let i = 1; i < lines.length; i++) {
              try {
                const entry = JSON.parse(lines[i]);
                if (entry.type === "message" && entry.message) {
                  const msg = entry.message;

                  // Extract first user message as preview
                  if (!preview && msg.role === "user") {
                    const content = msg.content;
                    if (typeof content === "string" && content) {
                      preview = content.slice(0, 200);
                    } else if (Array.isArray(content)) {
                      const texts = content
                        .filter((b: Record<string, unknown>) => b.type === "text")
                        .map((b: Record<string, unknown>) => (b.text as string) ?? "");
                      const joined = texts.join("");
                      if (joined) preview = joined.slice(0, 200);
                    }
                  }

                  // Accumulate cost from assistant messages
                  if (msg.role === "assistant" && msg.usage) {
                    const usage = msg.usage as Record<string, unknown>;
                    const costBlock = usage.cost as Record<string, number> | undefined;
                    if (costBlock) {
                      totalCost += costBlock.total ?? 0;
                    }
                    // last_tokens = context size of the last step
                    const inputTok = (usage.input as number) ?? 0;
                    const cacheRead = (usage.cacheRead as number) ?? 0;
                    const cacheWrite = (usage.cacheWrite as number) ?? 0;
                    const stepTotal = inputTok + cacheRead + cacheWrite;
                    if (stepTotal > 0) lastTokens = stepTotal;
                  }
                }
              } catch {
                // skip malformed lines
              }
            }

            // Fallback name: use preview if no sessionName
            if (!name) {
              name = preview || id.slice(0, 8);
            }

            entries.push({
              id,
              name,
              preview,
              timestamp,
              file: filePath,
              total_cost: Math.round(totalCost * 10000) / 10000,
              last_tokens: lastTokens,
            });
          } catch {
            // skip malformed files
          }
        }

      this.sendToClient({ type: "init_sessions", entries });
    } catch (err) {
      console.error(`[harness] sendInitSessions error:`, err);
    }
  }

  private sendResponse(response: Record<string, unknown>, id?: string): void {
    // IMPORTANT: Put `id` FIRST in the response object.
    // Rust's json_str_field() finds the FIRST occurrence of a key,
    // so if `id` comes after `data.model.id`, it will parse model.id as the request id.
    // Use explicit object creation to guarantee field order in JSON.stringify.
    const ordered: Record<string, unknown> = {};
    if (id !== undefined && id !== null) {
      ordered.id = id;
    }
    // Copy fields in order
    for (const key of Object.keys(response)) {
      if (key !== 'id') {
        ordered[key] = response[key];
      }
    }
    console.log(`[harness] sendResponse: command=${response.command}, id=${id ?? 'undefined'}, hasModel=${!!(response.data as any)?.model}`);
    console.log(`[harness] JSON keys order: ${Object.keys(ordered).join(', ')}`);
    this.sendToClient(ordered);
  }

  private sendToClient(data: unknown): void {
    if (!this.clientSocket || this.clientSocket.destroyed) return;

    try {
      const json = JSON.stringify(data);
      this.clientSocket.write(json + "\n");
    } catch (err) {
      console.error(`[harness] send error:`, err);
    }
  }
}
