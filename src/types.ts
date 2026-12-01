// TypeScript mirror of src-tauri/src/types.rs (same field names).

export const STYLE_KEYS = ["casual", "elegant", "fun", "professional"] as const;
export type StyleKey = (typeof STYLE_KEYS)[number];

export interface Mistake {
  /** Character offsets (not UTF-16 indices). */
  start: number;
  end: number;
  wrong: string;
  fix: string;
  category: string;
  explanations: Record<string, string>;
  /** False when the mistake could not be placed in the text. */
  located: boolean;
}

export type Styles = Record<StyleKey, string>;

export interface Suggestion {
  title: string;
  example: string;
  explanations: Record<string, string>;
}

export interface CheckResult {
  detected_language: string;
  mistakes: Mistake[];
  corrected: string;
  styles: Styles;
  suggestions: Suggestion[];
}

/** One complete part of a streamed answer (mirror of `ai_client::Part`). */
export type Part =
  | { kind: "language"; value: string }
  | { kind: "mistake"; index: number; mistake: Mistake }
  | { kind: "corrected"; value: string }
  | { kind: "style"; key: StyleKey; value: string }
  | { kind: "suggestion"; index: number; suggestion: Suggestion }
  | { kind: "reset" };

export interface SourceApp {
  id: string;
  name: string;
  is_terminal: boolean;
}

export interface Captured {
  text: string;
  from_selection: boolean;
  source_app: SourceApp | null;
  replace_allowed: boolean;
  too_long: boolean;
}

export type AppErrorKind =
  | "NotConfigured"
  | "Unreachable"
  | "Unauthorized"
  | "NotFound"
  | "RateLimited"
  | "Server"
  | "BadAnswer"
  | "Timeout"
  | "Cancelled"
  | "TooLong"
  | "Keyring"
  | "Accessibility"
  | "History"
  | "Hotkey"
  | "PasteFailed"
  | "KeysFailed"
  | "Other";

/** Flat object; the extra fields depend on `kind`. */
export interface AppError {
  kind: AppErrorKind;
  message: string;
  url?: string;
  model?: string;
  status?: number;
}

export interface Settings {
  base_url: string;
  model: string;
  explanation_languages: string[];
  hotkey: string;
  save_history: boolean;
}

/** What `get_settings` returns: the settings plus whether a key is saved (never the key). */
export interface SettingsView extends Settings {
  has_key: boolean;
}

export interface HistorySummary {
  id: number;
  /** RFC 3339, UTC. */
  created_at: string;
  detected_language: string;
  /** First line of the original, at most 80 characters. */
  first_line: string;
  mistake_count: number;
}

export interface HistoryEntry {
  id: number;
  created_at: string;
  original: string;
  detected_language: string;
  explanation_languages: string[];
  model: string;
  result: CheckResult;
}
