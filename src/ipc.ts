import { invoke } from "@tauri-apps/api/core";

// The only place in the UI that calls invoke(). Typed wrappers for each
// Tauri command are added here by the tasks that create the commands.
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}
