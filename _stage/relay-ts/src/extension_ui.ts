// Extension UI bridge — lets extensions (e.g. ask_user_question) reach the
// device client over the harness TCP protocol.
//
// Mirrors pi's own RPC-mode `createExtensionUIContext()` (dist/modes/rpc/rpc-mode.js):
// dialog methods (select/confirm/input/editor) emit an `extension_ui_request`
// event and block until the client answers with an `extension_ui_response`
// carrying the same id; fire-and-forget methods just emit. Unsupported TUI
// features degrade exactly like pi's RPC mode.

import * as crypto from "node:crypto";
import type { ExtensionUIContext } from "@earendil-works/pi-coding-agent";

/** Response the device client sends back over TCP. */
export interface RpcExtensionUIResponse {
  type: "extension_ui_response";
  id: string;
  value?: string;
  confirmed?: boolean;
  cancelled?: boolean;
}

type PendingResolver = (response: RpcExtensionUIResponse) => void;

interface PendingEntry {
  resolve: PendingResolver;
  reject: (err: Error) => void;
  cleanup?: () => void;
}

/** Parse a client response into what the dialog promise should resolve with. */
type ResponseParser<T> = (response: RpcExtensionUIResponse) => T;

function parseValue(response: RpcExtensionUIResponse): string | undefined {
  if (response.cancelled) return undefined;
  return response.value;
}

function parseConfirmed(response: RpcExtensionUIResponse): boolean {
  if (response.cancelled) return false;
  return response.confirmed ?? false;
}

/**
 * Create the extension UI context for one harness session.
 *
 * @param output   sink for events (typically sendToClient)
 * @param onOpen   called when a dialog opens / closes — lets the harness mark
 *                 the session as WaitingUserInput for the dashboard
 */
export function createExtensionUIContext(
  output: (obj: Record<string, unknown>) => void,
  onOpen?: (open: boolean) => void,
): ExtensionUIContext & {
  /** Handle an extension_ui_response from the client. Returns true if a dialog was resolved. */
  __resolve(response: RpcExtensionUIResponse): boolean;
  /** Cancel all pending dialogs (client disconnected / harness stopping). */
  __cancelAll(): void;
} {
  const pending = new Map<string, PendingEntry>();

  const resolvePending = (response: RpcExtensionUIResponse): boolean => {
    const entry = pending.get(response.id);
    if (!entry) return false;
    pending.delete(response.id);
    entry.cleanup?.();
    entry.resolve(response);
    return true;
  };

  /** Dialog methods: emit request, block until the client responds. */
  const dialogPromise = <T>(
    defaultValue: T,
    request: Record<string, unknown>,
    parseResponse: ResponseParser<T>,
  ): Promise<T> => {
    const id = crypto.randomUUID();
    return new Promise<T>((resolve, reject) => {
      pending.set(id, {
        resolve: (response) => {
          onOpen?.(false);
          resolve(parseResponse(response));
        },
        reject,
      });
      onOpen?.(true);
      output({ type: "extension_ui_request", id, ...request });
    });
  };

  const fireAndForget = (request: Record<string, unknown>): void => {
    output({ type: "extension_ui_request", id: crypto.randomUUID(), ...request });
  };

  const ui = {
    select: (title: string, options: string[], opts?: { timeout?: number }) =>
      dialogPromise(undefined, { method: "select", title, options, timeout: opts?.timeout }, parseValue),
    confirm: (title: string, message: string, opts?: { timeout?: number }) =>
      dialogPromise(false, { method: "confirm", title, message, timeout: opts?.timeout }, parseConfirmed),
    input: (title: string, placeholder?: string, opts?: { timeout?: number }) =>
      dialogPromise(undefined, { method: "input", title, placeholder, timeout: opts?.timeout }, parseValue),
    editor: (title: string, prefill?: string) =>
      dialogPromise(undefined, { method: "editor", title, prefill }, parseValue),

    notify(message: string, type?: "info" | "warning" | "error") {
      fireAndForget({ method: "notify", message, notifyType: type });
    },
    setStatus(key: string, text: string | undefined) {
      fireAndForget({ method: "setStatus", statusKey: key, statusText: text });
    },
    setWidget(key: string, content: string[] | undefined, options?: { placement?: "aboveEditor" | "belowEditor" }) {
      // Only string arrays supported over RPC — component factories are ignored.
      if (content === undefined || Array.isArray(content)) {
        fireAndForget({ method: "setWidget", widgetKey: key, widgetLines: content, widgetPlacement: options?.placement });
      }
    },
    setTitle(title: string) {
      fireAndForget({ method: "setTitle", title });
    },
    setEditorText(text: string) {
      fireAndForget({ method: "set_editor_text", text });
    },

    // ── TUI-only features — same no-op semantics as pi RPC mode ──
    onTerminalInput() {
      return () => {};
    },
    setWorkingMessage(_message?: string) {},
    setWorkingVisible(_visible: boolean) {},
    setWorkingIndicator(_options?: unknown) {},
    setHiddenThinkingLabel(_label?: string) {},
    setFooter(_factory: unknown) {},
    setHeader(_factory: unknown) {},
    pasteToEditor(text: string) {
      ui.setEditorText(text);
    },
    async custom() {
      return undefined;
    },
    getEditorText() {
      return "";
    },
    addAutocompleteProvider() {},
    setEditorComponent() {},
    getEditorComponent() {
      return undefined;
    },
    get theme() {
      return undefined;
    },
    getAllThemes() {
      return [];
    },
    getTheme(_name?: string) {
      return undefined;
    },
    setTheme(_name?: string) {
      return { success: false as const, error: "Theme switching not supported over TCP harness" };
    },
    getToolsExpanded() {
      return false;
    },
    setToolsExpanded(_expanded: boolean) {},
  } as unknown as ExtensionUIContext;

  return Object.assign(ui, {
    /** Handle an extension_ui_response from the client. Returns true if a dialog was resolved. */
    __resolve(response: RpcExtensionUIResponse): boolean {
      return resolvePending(response);
    },
    /** Cancel all pending dialogs (client disconnected / harness stopping). */
    __cancelAll(): void {
      for (const [id, entry] of pending) {
        pending.delete(id);
        entry.resolve({ type: "extension_ui_response", id, cancelled: true });
      }
      onOpen?.(false);
    },
  });
}

export type HarnessExtensionUI = ReturnType<typeof createExtensionUIContext>;
