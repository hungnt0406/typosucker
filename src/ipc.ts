import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppError, Captured, CheckResult, HistoryEntry, HistorySummary, Part, Settings, SettingsView } from "./types";

// The only place in the UI that calls invoke(). Typed wrappers for each
// Tauri command are added here by the tasks that create the commands.
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export const getSettings = () => call<SettingsView>("get_settings");

// `apiKey: null` keeps the saved key; `clearKey` removes it.
export const saveSettings = (settings: Settings, apiKey: string | null, clearKey: boolean) =>
  call<void>("save_settings", { settings, apiKey, clearKey });

// `apiKey: null` tests with the saved key.
export const testConnection = (settings: Settings, apiKey: string | null) =>
  call<void>("test_connection", { settings, apiKey });

// Newest first; an empty query lists everything.
export const historyList = (query: string) => call<HistorySummary[]>("history_list", { query });
export const historyGet = (id: number) => call<HistoryEntry | null>("history_get", { id });
export const historyDelete = (id: number) => call<void>("history_delete", { id });
export const historyClear = () => call<void>("history_clear");

// Panel opening. The backend emits `panel:open` (a Captured) and
// `panel:notice` (an AppError) to the panel window; both listeners resolve to
// a function that removes them.
export const onPanelOpen = (handler: (c: Captured) => void) =>
  listen<Captured>("panel:open", (e) => handler(e.payload));
export const onPanelNotice = (handler: (e: AppError) => void) =>
  listen<AppError>("panel:notice", (e) => handler(e.payload));
export const currentCapture = () => call<Captured | null>("current_capture");
export const openAccessibilitySettings = () => call<void>("open_accessibility_settings");
export const hidePanel = () => call<void>("hide_panel");

// Checking. `checkText` rejects with an AppError; `cancelCheck` aborts the running request.
// `onPart` gets each complete part of the answer while it streams; the promise still resolves with the final result.
export function checkText(text: string, onPart: (p: Part) => void = () => {}): Promise<CheckResult> {
  const channel = new Channel<Part>();
  channel.onmessage = onPart;
  return call<CheckResult>("check_text", { text, onPart: channel });
}
export const cancelCheck = () => call<void>("cancel_check");
export const openSettings = () => call<void>("open_settings");

// Copy and Replace. `replaceText` closes the panel and pastes into the source app;
// it rejects with an AppError (`PasteFailed` leaves the text on the clipboard; `KeysFailed` restores it).
export const copyText = (text: string) => call<void>("copy_text", { text });
export const replaceText = (text: string) => call<void>("replace_text", { text });
