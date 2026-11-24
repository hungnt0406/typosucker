import { invoke } from "@tauri-apps/api/core";
import type { Captured, HistoryEntry, HistorySummary, Settings, SettingsView } from "./types";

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

// Panel opening. The backend also emits `panel:open` (a Captured) and
// `panel:notice` (an AppError) to the panel window.
export const currentCapture = () => call<Captured | null>("current_capture");
export const openAccessibilitySettings = () => call<void>("open_accessibility_settings");
export const hidePanel = () => call<void>("hide_panel");
