import { invoke } from "@tauri-apps/api/core";
import type { Settings, SettingsView } from "./types";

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
