import type { AppError } from "../types";

export interface ErrorView {
  text: string;
  retry: boolean;
  openSettings: boolean;
}

/** The panel's text and buttons for an error (spec: failure handling). */
export function errorMessage(err: AppError, ctx: { baseUrl: string; model: string }): ErrorView {
  const view = (text: string, retry = false, openSettings = false): ErrorView => ({ text, retry, openSettings });
  switch (err.kind) {
    case "Unreachable":
      return view(`Cannot reach ${ctx.baseUrl}`, true);
    case "Unauthorized":
      return view("API key rejected", false, true);
    case "NotFound":
      return view(`${err.message} (model: ${ctx.model})`);
    case "RateLimited":
    case "Server":
      return view(`Error ${err.status}: ${err.message}`, true);
    case "BadAnswer":
      return view("The model returned an unreadable answer", true);
    case "Timeout":
      return view("No answer after 45 seconds", true);
    case "TooLong":
      return view("Text is too long (max 4000 characters)");
    case "Accessibility":
      return view("Typosucker needs the Accessibility permission to read your selection.");
    case "PasteFailed":
      return view("Could not paste; the text is on your clipboard");
    case "KeysFailed":
      return view("Could not paste; your clipboard was left as it was");
    case "NotConfigured":
      return view("Set the AI endpoint to start checking.", false, true);
    default:
      return view(err.message);
  }
}
