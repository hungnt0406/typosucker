import { describe, expect, it } from "vitest";
import { errorMessage } from "../../src/shared/errors";
import type { AppError } from "../../src/types";

const ctx = { baseUrl: "http://localhost:8317/v1", model: "gpt-x" };

const cases: Array<[AppError, string, boolean, boolean]> = [
  // error, text, retry, openSettings
  [{ kind: "Unreachable", message: "m", url: ctx.baseUrl }, "Cannot reach http://localhost:8317/v1", true, false],
  [{ kind: "Unauthorized", message: "m" }, "API key rejected", false, true],
  [{ kind: "NotFound", message: "no such model", model: "gpt-x" }, "no such model (model: gpt-x)", false, false],
  [{ kind: "RateLimited", message: "slow down", status: 429 }, "Error 429: slow down", true, false],
  [{ kind: "Server", message: "boom", status: 502 }, "Error 502: boom", true, false],
  [{ kind: "BadAnswer", message: "m" }, "The model returned an unreadable answer", true, false],
  [{ kind: "Timeout", message: "No answer for 20 seconds" }, "No answer for 20 seconds", true, false],
  [{ kind: "TooLong", message: "m" }, "Text is too long (max 4000 characters)", false, false],
  [
    { kind: "Accessibility", message: "m" },
    "Typosucker needs the Accessibility permission to read your selection.",
    false,
    false,
  ],
  [{ kind: "PasteFailed", message: "m" }, "Could not paste; the text is on your clipboard", false, false],
  [{ kind: "KeysFailed", message: "m" }, "Could not paste; your clipboard was left as it was", false, false],
  [{ kind: "NotConfigured", message: "m" }, "Set the AI endpoint to start checking.", false, true],
  [{ kind: "History", message: "disk full" }, "disk full", false, false],
];

describe("errorMessage", () => {
  it.each(cases)("%j", (err, text, retry, openSettings) => {
    expect(errorMessage(err, ctx)).toEqual({ text, retry, openSettings });
  });

  it("falls back to the message for a kind without its own text", () => {
    expect(errorMessage({ kind: "Other", message: "choose one or two languages" }, ctx).text).toBe(
      "choose one or two languages",
    );
  });
});
