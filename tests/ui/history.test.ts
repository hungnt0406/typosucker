import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CheckResult, HistoryEntry, HistorySummary } from "../../src/types";

vi.mock("../../src/ipc", () => ({
  historyList: vi.fn(),
  historyGet: vi.fn(),
  historyDelete: vi.fn(),
  historyClear: vi.fn(),
}));

import * as ipc from "../../src/ipc";
import { initHistory } from "../../src/history/history";

const summaries: HistorySummary[] = [
  { id: 2, created_at: "2026-11-23T10:30:00Z", detected_language: "English", first_line: "She go to school", mistake_count: 2 },
  { id: 1, created_at: "2026-11-22T08:00:00Z", detected_language: "Japanese", first_line: "私は学校に行く", mistake_count: 1 },
];

const result: CheckResult = {
  detected_language: "English",
  mistakes: [
    {
      start: 4,
      end: 6,
      wrong: "go",
      fix: "went",
      category: "verb tense",
      explanations: { English: "Past tense needed." },
      located: true,
    },
  ],
  corrected: "She went to school yesterday",
  styles: {
    casual: "Yesterday she went to school",
    elegant: "She attended school yesterday",
    fun: "She zoomed off to school yesterday",
    professional: "She attended school the previous day",
  },
  suggestions: [],
};

const entry: HistoryEntry = {
  id: 2,
  created_at: "2026-11-23T10:30:00Z",
  original: "She go to school yesterday",
  detected_language: "English",
  explanation_languages: ["English"],
  model: "gpt-x",
  result,
};

const flush = () => vi.advanceTimersByTimeAsync(0);

async function mount(): Promise<HTMLElement> {
  const root = document.createElement("div");
  document.body.replaceChildren(root);
  await initHistory(root);
  return root;
}

const rows = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>("#list li")];
const search = (root: HTMLElement, text: string) => {
  const box = root.querySelector<HTMLInputElement>("#search")!;
  box.value = text;
  box.dispatchEvent(new Event("input"));
};

beforeEach(() => {
  vi.resetAllMocks();
  vi.useFakeTimers();
  vi.mocked(ipc.historyList).mockResolvedValue(summaries);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("history window", () => {
  it("lists each check with date, language, first line and mistake count", async () => {
    const root = await mount();
    expect(ipc.historyList).toHaveBeenCalledWith("");
    const [first, second] = rows(root);
    expect(first.querySelector(".date")!.textContent).toBe(new Date("2026-11-23T10:30:00Z").toLocaleString());
    expect(first.querySelector(".language")!.textContent).toBe("English");
    expect(first.querySelector(".first-line")!.textContent).toBe("She go to school");
    expect(first.querySelector(".count")!.textContent).toBe("2 mistakes");
    expect(second.querySelector(".first-line")!.textContent).toBe("私は学校に行く");
    expect(second.querySelector(".count")!.textContent).toBe("1 mistake");
  });

  it("shows the first line, then a meta line with date, language and mistake count", async () => {
    const root = await mount();
    const [first, second] = rows(root);
    const meta = first.querySelector(".meta")!;
    expect(meta.textContent).toContain(new Date("2026-11-23T10:30:00Z").toLocaleString());
    expect(meta.textContent).toContain("English");
    expect(meta.textContent).toContain("2 mistakes");
    expect(first.querySelector(".first-line")!.textContent).toBe("She go to school");
    expect(first.querySelector(".first-line")!.compareDocumentPosition(meta) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(second.querySelector(".meta")!.textContent).toContain("1 mistake");
    expect(second.querySelector(".meta")!.textContent).not.toContain("1 mistakes");
  });

  it("labels the opened entry 'Entry'", async () => {
    const root = await mount();
    expect(root.querySelector("#detail .label")).toBeNull();
    vi.mocked(ipc.historyGet).mockResolvedValue(entry);
    rows(root)[0].querySelector<HTMLElement>(".open")!.click();
    await flush();
    expect(root.querySelector("#detail > .label")!.textContent).toBe("Entry");
  });

  it("uses a quiet Clear all button and a quiet Delete on every row", async () => {
    const root = await mount();
    expect(root.querySelector("#clear_all")!.className).toContain("btn");
    expect(rows(root)[0].querySelector(".delete")!.className).toContain("btn");
  });

  it("searches with the typed text, 200 ms after the last keystroke", async () => {
    const root = await mount();
    vi.mocked(ipc.historyList).mockClear();
    search(root, "g");
    await vi.advanceTimersByTimeAsync(150);
    search(root, "go");
    await vi.advanceTimersByTimeAsync(199);
    expect(ipc.historyList).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(ipc.historyList).toHaveBeenCalledTimes(1);
    expect(ipc.historyList).toHaveBeenCalledWith("go");
  });

  it("shows only the rows the search returns", async () => {
    const root = await mount();
    vi.mocked(ipc.historyList).mockResolvedValue([summaries[0]]);
    search(root, "go");
    await vi.advanceTimersByTimeAsync(200);
    expect(rows(root)).toHaveLength(1);
  });

  it("opens an entry with its original text, Copy buttons and no Replace", async () => {
    const root = await mount();
    vi.mocked(ipc.historyGet).mockResolvedValue(entry);
    rows(root)[0].querySelector<HTMLElement>(".open")!.click();
    await flush();
    expect(ipc.historyGet).toHaveBeenCalledWith(2);
    const detail = root.querySelector("#detail")!;
    expect(detail.textContent).toContain("She go to school yesterday");
    expect(detail.textContent).toContain("She went to school yesterday");
    expect(detail.textContent).toContain("Yesterday she went to school"); // the selected rewrite tab: Casual
    expect(detail.querySelectorAll("[role=tab]")).toHaveLength(4);
    expect(detail.querySelectorAll("button.copy").length).toBeGreaterThan(0);
    expect(detail.querySelectorAll("button.replace")).toHaveLength(0);
  });

  it("deletes an entry and drops its row", async () => {
    const root = await mount();
    vi.mocked(ipc.historyDelete).mockResolvedValue(undefined);
    vi.mocked(ipc.historyList).mockResolvedValue([summaries[1]]);
    rows(root)[0].querySelector<HTMLElement>(".delete")!.click();
    await flush();
    expect(ipc.historyDelete).toHaveBeenCalledWith(2);
    expect(rows(root)).toHaveLength(1);
    expect(rows(root)[0].querySelector(".first-line")!.textContent).toBe("私は学校に行く");
  });

  it("closes the detail when its entry is deleted", async () => {
    const root = await mount();
    vi.mocked(ipc.historyGet).mockResolvedValue(entry);
    vi.mocked(ipc.historyDelete).mockResolvedValue(undefined);
    rows(root)[0].querySelector<HTMLElement>(".open")!.click();
    await flush();
    vi.mocked(ipc.historyList).mockResolvedValue([summaries[1]]);
    rows(root)[0].querySelector<HTMLElement>(".delete")!.click();
    await flush();
    expect(root.querySelector("#detail")!.textContent).toBe("");
  });

  it("does not clear when the confirmation is declined", async () => {
    const root = await mount();
    vi.stubGlobal("confirm", vi.fn(() => false));
    root.querySelector<HTMLElement>("#clear_all")!.click();
    await flush();
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipc.historyClear).not.toHaveBeenCalled();
    expect(rows(root)).toHaveLength(2);
  });

  it("clears everything once confirmed", async () => {
    const root = await mount();
    vi.stubGlobal("confirm", vi.fn(() => true));
    vi.mocked(ipc.historyClear).mockResolvedValue(undefined);
    vi.mocked(ipc.historyList).mockResolvedValue([]);
    root.querySelector<HTMLElement>("#clear_all")!.click();
    await flush();
    expect(ipc.historyClear).toHaveBeenCalledTimes(1);
    expect(rows(root)).toHaveLength(0);
  });

  it("shows a History error instead of the list", async () => {
    vi.mocked(ipc.historyList).mockRejectedValue({ kind: "History", message: "unable to open database file" });
    const root = await mount();
    expect(root.querySelector("#error")!.textContent).toBe("unable to open database file");
    expect(root.querySelector<HTMLElement>("#list")!.hidden).toBe(true);
  });

  // The window is created hidden at startup and only hidden/shown afterwards,
  // so it must reload when it is shown or focused again (FR-051, story 5.1).
  const showAgain = async () => {
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    await flush();
  };

  it("lists checks made after startup when the window is focused", async () => {
    vi.mocked(ipc.historyList).mockResolvedValue([]);
    const root = await mount();
    expect(rows(root)).toHaveLength(0);
    vi.mocked(ipc.historyList).mockResolvedValue(summaries);
    window.dispatchEvent(new Event("focus"));
    await flush();
    expect(rows(root)).toHaveLength(2);
  });

  it("lists new checks when the hidden window is shown again, and again after another check", async () => {
    vi.mocked(ipc.historyList).mockResolvedValue([]);
    const root = await mount();
    vi.mocked(ipc.historyList).mockResolvedValue([summaries[1]]);
    await showAgain();
    expect(rows(root)).toHaveLength(1);
    vi.mocked(ipc.historyList).mockResolvedValue(summaries);
    await showAgain();
    expect(rows(root)).toHaveLength(2);
  });

  it("keeps the active search when refreshing on focus", async () => {
    const root = await mount();
    search(root, "go");
    await vi.advanceTimersByTimeAsync(200);
    vi.mocked(ipc.historyList).mockClear();
    window.dispatchEvent(new Event("focus"));
    await flush();
    expect(ipc.historyList).toHaveBeenCalledWith("go");
  });

  it("brings the list back when a later search succeeds", async () => {
    vi.mocked(ipc.historyList).mockRejectedValueOnce({ kind: "History", message: "boom" });
    const root = await mount();
    vi.mocked(ipc.historyList).mockResolvedValue(summaries);
    search(root, "a");
    await vi.advanceTimersByTimeAsync(200);
    expect(root.querySelector("#error")!.textContent).toBe("");
    expect(rows(root)).toHaveLength(2);
  });
});
