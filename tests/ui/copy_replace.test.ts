import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppError, Captured, CheckResult, HistoryEntry, Part, SettingsView } from "../../src/types";

vi.mock("../../src/ipc", () => ({
  getSettings: vi.fn(),
  checkText: vi.fn(),
  cancelCheck: vi.fn(),
  currentCapture: vi.fn(),
  hidePanel: vi.fn(),
  openSettings: vi.fn(),
  openAccessibilitySettings: vi.fn(),
  onPanelOpen: vi.fn(),
  onPanelNotice: vi.fn(),
  copyText: vi.fn(),
  replaceText: vi.fn(),
  historyList: vi.fn(),
  historyGet: vi.fn(),
  historyDelete: vi.fn(),
  historyClear: vi.fn(),
}));

import * as ipc from "../../src/ipc";
import { initHistory } from "../../src/history/history";
import { initPanel } from "../../src/panel/panel";

const settings: SettingsView = {
  base_url: "http://localhost:8317/v1",
  model: "gpt-x",
  explanation_languages: ["English"],
  hotkey: "Alt+Command+G",
  save_history: true,
  has_key: true,
};

const result: CheckResult = {
  detected_language: "English",
  mistakes: [],
  corrected: "She went to school yesterday",
  styles: {
    casual: "Yesterday she went to school",
    elegant: "She attended school yesterday",
    fun: "She zoomed off to school yesterday",
    professional: "She attended school the previous day",
  },
  suggestions: [],
};

const captured: Captured = {
  text: "She go to school yesterday",
  from_selection: true,
  source_app: { id: "com.apple.TextEdit", name: "TextEdit", is_terminal: false },
  replace_allowed: true,
  too_long: false,
};

const pasteFailed: AppError = { kind: "PasteFailed", message: "any text from the backend" };
const PASTE_FAILED_TEXT = "Could not paste; the text is on your clipboard";

let emitOpen: (c: Captured) => void;
let emitNotice: (e: AppError) => void;

const flush = () => vi.advanceTimersByTimeAsync(0);
const $ = <T extends HTMLElement = HTMLElement>(root: ParentNode, sel: string) => root.querySelector<T>(sel)!;

/** The row of one version (Corrected, Casual, ...) in the result. A rewrite is shown by selecting its tab first. */
function version(root: ParentNode, label: string): HTMLElement {
  [...root.querySelectorAll<HTMLElement>("[role=tab]")].find((t) => t.textContent === label)?.click();
  const row = [...root.querySelectorAll<HTMLElement>(".version")].find((r) => $(r, "strong").textContent === label);
  if (!row) throw new Error(`no version ${label}`);
  return row;
}

async function panelWithResult(): Promise<HTMLElement> {
  const root = document.createElement("div");
  document.body.replaceChildren(root);
  await initPanel(root);
  emitOpen(captured);
  await flush();
  return root;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
  vi.mocked(ipc.getSettings).mockResolvedValue(settings);
  vi.mocked(ipc.currentCapture).mockResolvedValue(null);
  vi.mocked(ipc.checkText).mockResolvedValue(result);
  vi.mocked(ipc.cancelCheck).mockResolvedValue(undefined);
  vi.mocked(ipc.copyText).mockResolvedValue(undefined);
  vi.mocked(ipc.replaceText).mockResolvedValue(undefined);
  vi.mocked(ipc.onPanelOpen).mockImplementation(async (cb) => {
    emitOpen = cb;
    return () => {};
  });
  vi.mocked(ipc.onPanelNotice).mockImplementation(async (cb) => {
    emitNotice = cb;
    return () => {};
  });
  Element.prototype.scrollIntoView = vi.fn();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("Copy", () => {
  it("writes that version with copy_text, shows Copied for 2 s, then the label returns", async () => {
    const root = await panelWithResult();
    const copy = $(version(root, "Casual"), ".copy");
    expect(copy.textContent).toBe("Copy");

    copy.click();
    await flush();
    expect(ipc.copyText).toHaveBeenCalledTimes(1);
    expect(ipc.copyText).toHaveBeenCalledWith("Yesterday she went to school");
    expect(copy.textContent).toBe("Copied");

    await vi.advanceTimersByTimeAsync(1999);
    expect(copy.textContent).toBe("Copied");
    await vi.advanceTimersByTimeAsync(1);
    expect(copy.textContent).toBe("Copy");
  });

  it("another Copy click restarts the 2 s", async () => {
    const root = await panelWithResult();
    const copy = $(version(root, "Fun"), ".copy");
    copy.click();
    await vi.advanceTimersByTimeAsync(1500);
    copy.click();
    await vi.advanceTimersByTimeAsync(1500);
    expect(copy.textContent).toBe("Copied");
    await vi.advanceTimersByTimeAsync(500);
    expect(copy.textContent).toBe("Copy");
  });

  it("does not claim Copied when the clipboard write fails, and shows why", async () => {
    vi.mocked(ipc.copyText).mockRejectedValue({ kind: "Other", message: "cannot write the clipboard: busy" });
    const root = await panelWithResult();
    const copy = $(version(root, "Corrected"), ".copy");
    copy.click();
    await flush();
    expect(copy.textContent).toBe("Copy");
    expect($(root, "#notice").textContent).toContain("cannot write the clipboard: busy");
  });
});

describe("Replace", () => {
  it("sends that version's text to replace_text", async () => {
    const root = await panelWithResult();
    $(version(root, "Elegant"), ".replace").click();
    await flush();
    expect(ipc.replaceText).toHaveBeenCalledTimes(1);
    expect(ipc.replaceText).toHaveBeenCalledWith("She attended school yesterday");
  });

  it("has no Replace button when the capture does not allow it", async () => {
    const root = document.createElement("div");
    document.body.replaceChildren(root);
    await initPanel(root);
    emitOpen({ ...captured, replace_allowed: false });
    await flush();
    expect(root.querySelector(".replace")).toBeNull();
    expect(root.querySelector(".copy")).not.toBeNull();
  });

  it("PasteFailed from replace_text shows the clipboard notice", async () => {
    vi.mocked(ipc.replaceText).mockRejectedValue(pasteFailed);
    const root = await panelWithResult();
    $(version(root, "Casual"), ".replace").click();
    await flush();
    expect($(root, "#notice").textContent).toContain(PASTE_FAILED_TEXT);
  });

  it("KeysFailed from replace_text says the clipboard was left as it was, not that the text is on it", async () => {
    vi.mocked(ipc.replaceText).mockRejectedValue({ kind: "KeysFailed", message: "any text from the backend" });
    const root = await panelWithResult();
    $(version(root, "Casual"), ".replace").click();
    await flush();
    const text = $(root, "#notice").textContent;
    expect(text).toContain("Could not paste; your clipboard was left as it was");
    expect(text).not.toContain(PASTE_FAILED_TEXT);
  });

  it("Accessibility from replace_text shows the permission notice and its button opens System Settings", async () => {
    vi.mocked(ipc.replaceText).mockRejectedValue({ kind: "Accessibility", message: "any text from the backend" });
    const root = await panelWithResult();
    $(version(root, "Casual"), ".replace").click();
    await flush();
    const notice = $(root, "#notice");
    expect(notice.textContent).toContain("Typosucker needs the Accessibility permission to read your selection.");
    $(notice, "button.open-accessibility").click();
    expect(notice.querySelector("button")!.textContent).toBe("Open System Settings");
    expect(ipc.openAccessibilitySettings).toHaveBeenCalledTimes(1);
  });

  it("PasteFailed sent by the backend as panel:notice shows the same notice", async () => {
    const root = await panelWithResult();
    emitNotice(pasteFailed);
    expect($(root, "#notice").textContent).toContain(PASTE_FAILED_TEXT);
  });
});

describe("while the check is still running", () => {
  async function pending() {
    let onPart!: (p: Part) => void;
    let finish!: (r: CheckResult) => void;
    vi.mocked(ipc.checkText).mockImplementation((_t, cb) => {
      onPart = cb!;
      return new Promise((resolve) => (finish = resolve));
    });
    const root = document.createElement("div");
    document.body.replaceChildren(root);
    await initPanel(root);
    emitOpen(captured);
    await flush();
    return { root, part: (p: Part) => onPart(p), finish: (r: CheckResult) => finish(r) };
  }

  /** The Copy label of a version, looked up afresh because every part re-renders. */
  const label = (root: ParentNode, name: string) => $(version(root, name), ".copy").textContent;

  describe("Copied feedback (FR-030: 2 s)", () => {
    async function copiedCorrected() {
      const p = await pending();
      p.part({ kind: "corrected", value: result.corrected });
      $(version(p.root, "Corrected"), ".copy").click();
      await flush();
      expect(label(p.root, "Corrected")).toBe("Copied");
      return p;
    }

    it("survives parts that arrive during the 2 s, and ends 2 s after the click", async () => {
      const { root, part } = await copiedCorrected();
      await vi.advanceTimersByTimeAsync(1000);
      part({ kind: "style", key: "casual", value: result.styles.casual });
      expect(label(root, "Corrected")).toBe("Copied");
      await vi.advanceTimersByTimeAsync(900);
      part({ kind: "style", key: "elegant", value: result.styles.elegant });
      expect(label(root, "Corrected")).toBe("Copied");
      await vi.advanceTimersByTimeAsync(99);
      expect(label(root, "Corrected")).toBe("Copied");
      await vi.advanceTimersByTimeAsync(1);
      expect(label(root, "Corrected")).toBe("Copy");
    });

    it("survives the final result when the version is the same, for the rest of the 2 s", async () => {
      const { root, finish } = await copiedCorrected();
      await vi.advanceTimersByTimeAsync(500);
      finish(result);
      await flush();
      expect(label(root, "Corrected")).toBe("Copied");
      await vi.advanceTimersByTimeAsync(1499);
      expect(label(root, "Corrected")).toBe("Copied");
      await vi.advanceTimersByTimeAsync(1);
      expect(label(root, "Corrected")).toBe("Copy");
    });

    it("is not kept for a different text of the same version", async () => {
      const { root, finish } = await copiedCorrected();
      finish({ ...result, corrected: "She went to school yesterday." });
      await flush();
      expect(label(root, "Corrected")).toBe("Copy");
    });

    it("is not kept for a new check", async () => {
      const { root, finish } = await copiedCorrected();
      emitOpen(captured);
      await flush();
      expect(root.querySelector(".copy")).toBeNull(); // the new check starts with placeholders
      finish(result);
      await flush();
      expect(label(root, "Corrected")).toBe("Copy");
    });

    it("applies to a copy that finishes after a part re-rendered the button", async () => {
      const { root, part } = await pending();
      let done!: () => void;
      vi.mocked(ipc.copyText).mockImplementation(() => new Promise<void>((r) => (done = r)));
      part({ kind: "corrected", value: result.corrected });
      $(version(root, "Corrected"), ".copy").click();
      part({ kind: "style", key: "casual", value: result.styles.casual });
      done();
      await flush();
      expect(label(root, "Corrected")).toBe("Copied");
    });
  });

  it("Copy on the corrected text works before the suggestions arrive", async () => {
    const { root, part } = await pending();
    part({ kind: "corrected", value: result.corrected });
    $(version(root, "Corrected"), ".copy").click();
    await flush();
    expect(ipc.copyText).toHaveBeenCalledWith("She went to school yesterday");
  });

  it("Replace on a streamed rewrite cancels the check, then pastes", async () => {
    const { root, part } = await pending();
    part({ kind: "style", key: "casual", value: result.styles.casual });
    $(version(root, "Casual"), ".replace").click();
    await flush();
    expect(ipc.cancelCheck).toHaveBeenCalledTimes(1);
    expect(ipc.replaceText).toHaveBeenCalledWith("Yesterday she went to school");
    expect(vi.mocked(ipc.cancelCheck).mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(ipc.replaceText).mock.invocationCallOrder[0],
    );
  });
});

describe("History window Copy", () => {
  it("copies a version of an opened entry and offers no Replace", async () => {
    const entry: HistoryEntry = {
      id: 2,
      created_at: "2026-11-23T10:30:00Z",
      original: captured.text,
      detected_language: "English",
      explanation_languages: ["English"],
      model: "gpt-x",
      result,
    };
    vi.mocked(ipc.historyList).mockResolvedValue([
      { id: 2, created_at: entry.created_at, detected_language: "English", first_line: "She go", mistake_count: 0 },
    ]);
    vi.mocked(ipc.historyGet).mockResolvedValue(entry);
    const root = document.createElement("div");
    document.body.replaceChildren(root);
    await initHistory(root);
    await flush();

    $(root, "li .open").click();
    await flush();
    expect(root.querySelector(".replace")).toBeNull();
    const copy = $(version(root, "Professional"), ".copy");
    copy.click();
    await flush();
    expect(ipc.copyText).toHaveBeenCalledWith("She attended school the previous day");
    expect(copy.textContent).toBe("Copied");
  });
});
