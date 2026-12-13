/// <reference types="vite/client" />
import { beforeEach, describe, expect, it, vi } from "vitest";
import panelCss from "../../src/panel/panel.css?raw";
import type { AppError, Captured, CheckResult, Part, SettingsView } from "../../src/types";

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
}));

import * as ipc from "../../src/ipc";
import { initPanel } from "../../src/panel/panel";
import { renderResult } from "../../src/panel/render";

const settings: SettingsView = {
  base_url: "http://localhost:8317/v1",
  model: "gpt-x",
  explanation_languages: ["Vietnamese", "English"],
  hotkey: "Alt+Command+G",
  save_history: true,
  has_key: true,
};

const TEXT = "She go to school yesterday";

const result: CheckResult = {
  detected_language: "English",
  mistakes: [
    {
      start: 4,
      end: 6,
      wrong: "go",
      fix: "went",
      category: "verb tense",
      // BTreeMap order on the wire: English before Vietnamese.
      explanations: { English: "Past tense needed.", Vietnamese: "Cần thì quá khứ." },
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
  suggestions: [
    {
      title: "Use 'attend'",
      example: "She attends class",
      explanations: { English: "More formal.", Vietnamese: "Trang trọng hơn." },
    },
  ],
};

const captured = (over: Partial<Captured> = {}): Captured => ({
  text: TEXT,
  from_selection: true,
  source_app: { id: "com.apple.TextEdit", name: "TextEdit", is_terminal: false },
  replace_allowed: true,
  too_long: false,
  ...over,
});

let emitOpen: (c: Captured) => void;
let emitNotice: (e: AppError) => void;

const flush = () => new Promise((r) => setTimeout(r, 0));

async function mount(): Promise<HTMLElement> {
  const root = document.createElement("div");
  document.body.replaceChildren(root);
  await initPanel(root);
  return root;
}

async function open(root: HTMLElement, c: Captured = captured()) {
  emitOpen(c);
  await flush();
  return root;
}

const $ = <T extends HTMLElement = HTMLElement>(root: ParentNode, sel: string) => root.querySelector<T>(sel)!;
const input = (root: HTMLElement) => $<HTMLTextAreaElement>(root, "#input");

beforeEach(() => {
  vi.resetAllMocks();
  document.head.replaceChildren();
  vi.mocked(ipc.getSettings).mockResolvedValue(settings);
  vi.mocked(ipc.currentCapture).mockResolvedValue(null);
  vi.mocked(ipc.checkText).mockResolvedValue(result);
  vi.mocked(ipc.cancelCheck).mockResolvedValue(undefined);
  vi.mocked(ipc.hidePanel).mockResolvedValue(undefined);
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

describe("opening", () => {
  it("fills the input, checks once and shows loading with Cancel", async () => {
    let finish!: (r: CheckResult) => void;
    vi.mocked(ipc.checkText).mockReturnValue(new Promise((r) => (finish = r)));
    const root = await mount();
    await open(root);
    expect(input(root).value).toBe(TEXT);
    expect(ipc.checkText).toHaveBeenCalledTimes(1);
    expect(ipc.checkText).toHaveBeenCalledWith(TEXT, expect.any(Function));
    expect($(root, "#loading").hidden).toBe(false);
    expect($(root, "#cancel")).toBeTruthy();
    finish(result);
    await flush();
    expect($(root, "#loading").hidden).toBe(true);
  });

  it("opens with an empty, focused input and sends nothing when there is no text", async () => {
    const root = await mount();
    await open(root, captured({ text: "", from_selection: false, replace_allowed: false }));
    expect(input(root).value).toBe("");
    expect(document.activeElement).toBe(input(root));
    expect(ipc.checkText).not.toHaveBeenCalled();
  });

  it("opens from current_capture when the open event was missed", async () => {
    vi.mocked(ipc.currentCapture).mockResolvedValue(captured());
    const root = await mount();
    await flush();
    expect(input(root).value).toBe(TEXT);
    expect(ipc.checkText).toHaveBeenCalledTimes(1);
  });

  it("does not check twice when both the event and current_capture deliver the capture", async () => {
    let release!: (c: Captured | null) => void;
    vi.mocked(ipc.currentCapture).mockReturnValue(new Promise((r) => (release = r)));
    const root = document.createElement("div");
    document.body.replaceChildren(root);
    const started = initPanel(root);
    await flush();
    emitOpen(captured());
    release(captured());
    await started;
    await flush();
    expect(ipc.checkText).toHaveBeenCalledTimes(1);
  });

  it("shows the message and sends nothing for a too-long capture", async () => {
    const root = await mount();
    await open(root, captured({ text: "a".repeat(4001), too_long: true }));
    expect($(root, "#error").textContent).toContain("Text is too long (max 4000 characters)");
    expect(ipc.checkText).not.toHaveBeenCalled();
    expect(input(root).value).toHaveLength(4001);
  });

  it("shows a notice from the backend, with a button for Accessibility", async () => {
    const root = await mount();
    await open(root, captured({ text: "", from_selection: false, replace_allowed: false }));
    emitNotice({ kind: "Accessibility", message: "m" });
    await flush();
    expect($(root, "#notice").textContent).toContain(
      "Typosucker needs the Accessibility permission to read your selection.",
    );
    $(root, "#notice button.open-accessibility").click();
    expect(ipc.openAccessibilitySettings).toHaveBeenCalledTimes(1);
  });
});

describe("checking", () => {
  it("checks the edited text on the Check button, Cmd+Enter and Ctrl+Enter", async () => {
    const root = await mount();
    await open(root, captured({ text: "", from_selection: false, replace_allowed: false }));
    input(root).value = "  She go home  ";
    $(root, "#check").click();
    await flush();
    expect(ipc.checkText).toHaveBeenLastCalledWith("She go home", expect.any(Function));

    input(root).value = "Me likes it";
    input(root).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }));
    await flush();
    expect(ipc.checkText).toHaveBeenLastCalledWith("Me likes it", expect.any(Function));

    input(root).value = "Him go";
    input(root).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }));
    await flush();
    expect(ipc.checkText).toHaveBeenLastCalledWith("Him go", expect.any(Function));
    expect(ipc.checkText).toHaveBeenCalledTimes(3);
  });

  it("does not check an empty box and a plain Enter does not check", async () => {
    const root = await mount();
    await open(root, captured({ text: "", from_selection: false, replace_allowed: false }));
    $(root, "#check").click();
    input(root).value = "text";
    input(root).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(ipc.checkText).not.toHaveBeenCalled();
  });

  it("shows the sections in order, with one explanation block per language in settings order", async () => {
    const root = await mount();
    await open(root);
    const out = $(root, "#result");
    expect([...out.children].map((c) => c.className.split(" ")[0])).toEqual([
      "original",
      "mistakes",
      "corrected",
      "styles",
      "suggestions",
    ]);
    expect([...out.children].map((c) => $(c as HTMLElement, ".label").textContent?.trim().split(" ")[0])).toEqual([
      "Original",
      "Mistakes",
      "Corrected",
      "Rewrites",
      "Suggestions",
    ]);
    // The detected language is a tag in the Original label, not a line of its own.
    expect($(out, ".original .label .tag.detected-language").textContent).toBe("English");
    expect($(out, ".original-text").textContent).toBe(TEXT);

    const item = $(out, ".mistakes li");
    expect(item.textContent).toContain("go → went");
    expect(item.textContent).toContain("verb tense");
    const blocks = [...item.querySelectorAll(".explanation")];
    expect(blocks.map((b) => $(b as HTMLElement, "strong").textContent)).toEqual(["Vietnamese", "English"]);
    expect(blocks.map((b) => b.textContent)).toEqual([
      expect.stringContaining("Cần thì quá khứ."),
      expect.stringContaining("Past tense needed."),
    ]);

    expect($(out, ".corrected").textContent).toContain("She went to school yesterday");
    expect([...out.querySelectorAll(".styles [role=tab]")].map((t) => t.textContent)).toEqual([
      "Casual",
      "Elegant",
      "Fun",
      "Professional",
    ]);
    expect($(out, ".styles .version").textContent).toContain("Yesterday she went to school");

    const tip = $(out, ".suggestions .suggestion");
    expect(tip.textContent).toContain("Use 'attend'");
    expect(tip.textContent).toContain("She attends class");
    expect(tip.textContent).toContain("Trang trọng hơn.");
    expect(tip.textContent).toContain("More formal.");
  });

  it("says there are no mistakes and still shows styles and suggestions", async () => {
    vi.mocked(ipc.checkText).mockResolvedValue({ ...result, mistakes: [] });
    const root = await mount();
    await open(root);
    const out = $(root, "#result");
    expect($(out, ".mistakes").textContent).toContain("No mistakes found");
    expect(out.querySelectorAll(".styles [role=tab]")).toHaveLength(4);
    expect(out.querySelectorAll(".styles .version")).toHaveLength(1);
    expect(out.querySelectorAll(".suggestions .suggestion")).toHaveLength(1);
  });

  it("links a list item and its highlight in both directions, and click scrolls to the other", async () => {
    const root = await mount();
    await open(root);
    const mark = $(root, "#result mark");
    const item = $(root, "#result .mistakes li");
    expect(mark.textContent).toBe("go");

    item.dispatchEvent(new MouseEvent("mouseenter"));
    expect(mark.classList.contains("active")).toBe(true);
    item.dispatchEvent(new MouseEvent("mouseleave"));
    expect(mark.classList.contains("active")).toBe(false);

    mark.dispatchEvent(new MouseEvent("mouseenter"));
    expect(item.classList.contains("active")).toBe(true);
    mark.dispatchEvent(new MouseEvent("mouseleave"));
    expect(item.classList.contains("active")).toBe(false);

    item.click();
    expect(mark.scrollIntoView).toHaveBeenCalled();
    mark.click();
    expect(item.scrollIntoView).toHaveBeenCalled();
  });

  it("Cancel calls cancel_check, removes loading and keeps the text", async () => {
    vi.mocked(ipc.checkText).mockReturnValue(new Promise(() => {}));
    const root = await mount();
    await open(root);
    $(root, "#cancel").click();
    await flush();
    expect(ipc.cancelCheck).toHaveBeenCalledTimes(1);
    expect($(root, "#loading").hidden).toBe(true);
    expect(input(root).value).toBe(TEXT);
  });

  it("ignores an answer that arrives after Cancel", async () => {
    let finish!: (r: CheckResult) => void;
    vi.mocked(ipc.checkText).mockReturnValue(new Promise((r) => (finish = r)));
    const root = await mount();
    await open(root);
    $(root, "#cancel").click();
    finish(result);
    await flush();
    expect($(root, "#result").children).toHaveLength(0);
  });

  it("a Cancelled error after Cancel shows nothing", async () => {
    let fail!: (e: AppError) => void;
    vi.mocked(ipc.checkText).mockReturnValue(new Promise((_, rej) => (fail = rej)));
    const root = await mount();
    await open(root);
    $(root, "#cancel").click();
    fail({ kind: "Cancelled", message: "Cancelled" });
    await flush();
    expect($(root, "#error").textContent).toBe("");
  });

  describe("while Settings is still loading", () => {
    let settingsReady!: () => void;
    beforeEach(() => {
      vi.mocked(ipc.getSettings).mockReturnValue(new Promise((r) => (settingsReady = () => r(settings))));
    });

    it("Cancel sends nothing to the endpoint", async () => {
      const root = await mount();
      await open(root);
      $(root, "#cancel").click();
      settingsReady();
      await flush();
      expect(ipc.cancelCheck).toHaveBeenCalledTimes(1);
      expect(ipc.checkText).not.toHaveBeenCalled();
      expect($(root, "#loading").hidden).toBe(true);
    });

    it("reopening with an empty capture sends nothing", async () => {
      const root = await mount();
      await open(root);
      await open(root, captured({ text: "", from_selection: false, replace_allowed: false }));
      settingsReady();
      await flush();
      expect(ipc.checkText).not.toHaveBeenCalled();
    });

    it("reopening with a too-long capture sends nothing", async () => {
      const root = await mount();
      await open(root);
      await open(root, captured({ text: "a".repeat(4001), too_long: true }));
      settingsReady();
      await flush();
      expect(ipc.checkText).not.toHaveBeenCalled();
    });

    it("reopening with new text sends only the new text", async () => {
      const root = await mount();
      await open(root);
      await open(root, captured({ text: "Me likes it" }));
      settingsReady();
      await flush();
      expect(ipc.checkText).toHaveBeenCalledTimes(1);
      expect(ipc.checkText).toHaveBeenCalledWith("Me likes it", expect.any(Function));
    });
  });

  it("Esc hides the panel", async () => {
    const root = await mount();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(ipc.hidePanel).toHaveBeenCalledTimes(1);
    expect(root.isConnected).toBe(true);
  });
});

describe("streaming", () => {
  /** Starts a check that stays pending; returns the part callback and the way to finish or fail it. */
  async function streaming() {
    let onPart!: (p: Part) => void;
    let finish!: (r: CheckResult) => void;
    let fail!: (e: AppError) => void;
    vi.mocked(ipc.checkText).mockImplementation((_t, cb) => {
      onPart = cb!;
      return new Promise((res, rej) => ((finish = res), (fail = rej)));
    });
    const root = await mount();
    await open(root);
    return { root, out: $(root, "#result"), part: (p: Part) => onPart(p), finish, fail };
  }

  it("shows placeholders, then each part as it arrives, then the final result", async () => {
    const { root, out, part, finish } = await streaming();
    expect(out.querySelectorAll(".skeleton").length).toBeGreaterThanOrEqual(4);
    expect($(out, ".original-text").textContent).toBe(TEXT);
    part({ kind: "language", value: "English" });
    part({ kind: "mistake", index: 0, mistake: result.mistakes[0] });
    expect($(out, ".mistakes li").textContent).toContain("go → went");
    expect($(out, "mark.mistake").textContent).toBe("go");
    expect($(out, ".suggestions .skeleton")).toBeTruthy();
    part({ kind: "corrected", value: result.corrected });
    expect($(out, ".corrected").textContent).toContain(result.corrected);
    expect($(out, ".corrected .skeleton")).toBeNull();
    finish(result);
    await flush();
    expect(out.querySelectorAll(".skeleton")).toHaveLength(0);
    expect($(root, "#loading").hidden).toBe(true);
  });

  it("keeps the Mistakes placeholder until the corrected text arrives, then says none were found", async () => {
    const { out, part } = await streaming();
    part({ kind: "language", value: "English" });
    expect($(out, ".mistakes .skeleton")).toBeTruthy();
    expect($(out, ".mistakes").textContent).not.toContain("No mistakes found");
    part({ kind: "corrected", value: TEXT });
    expect($(out, ".mistakes .skeleton")).toBeNull();
    expect($(out, ".mistakes").textContent).toContain("No mistakes found");
  });

  it("shows rewrites and suggestions as they arrive, by index", async () => {
    const { out, part } = await streaming();
    expect(out.querySelectorAll(".styles [role=tab]")).toHaveLength(4);
    part({ kind: "style", key: "fun", value: result.styles.fun });
    // Casual is selected and has not arrived: a placeholder, not a version.
    expect(out.querySelectorAll(".styles .version")).toHaveLength(0);
    expect($(out, ".styles .skeleton")).toBeTruthy();
    $(out, ".styles [role=tab]:nth-child(3)").click();
    expect($(out, ".styles .version").textContent).toContain(result.styles.fun);
    expect($(out, ".styles .skeleton")).toBeNull();
    for (const key of ["casual", "elegant", "professional"] as const) part({ kind: "style", key, value: result.styles[key] });
    // The tab the owner picked is kept across the re-renders.
    expect($(out, ".styles [aria-selected=true]").textContent).toBe("Fun");
    expect($(out, ".styles .version").textContent).toContain(result.styles.fun);
    part({ kind: "suggestion", index: 1, suggestion: result.suggestions[0] });
    expect(out.querySelectorAll(".suggestions .suggestion")).toHaveLength(1);
  });

  it("clears shown parts on reset", async () => {
    const { out, part } = await streaming();
    part({ kind: "language", value: "English" });
    part({ kind: "mistake", index: 0, mistake: result.mistakes[0] });
    expect(out.querySelectorAll(".mistakes li")).toHaveLength(1);
    part({ kind: "reset" });
    expect(out.querySelectorAll(".mistakes li")).toHaveLength(0);
    expect($(out, ".detected-language")).toBeNull();
    expect(out.querySelectorAll(".skeleton").length).toBeGreaterThanOrEqual(4);
  });

  it("ignores parts that arrive after Cancel", async () => {
    const { root, out, part } = await streaming();
    part({ kind: "language", value: "English" });
    $(root, "#cancel").click();
    part({ kind: "mistake", index: 0, mistake: result.mistakes[0] });
    expect(out.querySelectorAll(".mistakes li")).toHaveLength(0);
    expect(out.querySelectorAll(".skeleton")).toHaveLength(0);
  });

  it("ignores parts of an older check once a newer one has started", async () => {
    const callbacks: Array<(p: Part) => void> = [];
    vi.mocked(ipc.checkText).mockImplementation((_t, cb) => {
      callbacks.push(cb!);
      return new Promise(() => {});
    });
    const root = await mount();
    await open(root);
    await open(root, captured({ text: "Me likes it" }));
    expect(callbacks).toHaveLength(2);
    callbacks[0]({ kind: "mistake", index: 0, mistake: result.mistakes[0] });
    expect(root.querySelectorAll("#result .mistakes li")).toHaveLength(0);
    callbacks[1]({ kind: "mistake", index: 0, mistake: result.mistakes[0] });
    expect(root.querySelectorAll("#result .mistakes li")).toHaveLength(1);
  });

  it("keeps shown parts and shows the error when the stream fails", async () => {
    const { root, out, part, fail } = await streaming();
    part({ kind: "corrected", value: result.corrected });
    fail({ kind: "Timeout", message: "No answer for 20 seconds" });
    await flush();
    expect($(root, "#error").textContent).toContain("No answer for 20 seconds");
    expect($(out, ".corrected").textContent).toContain(result.corrected);
    expect(out.querySelectorAll(".skeleton")).toHaveLength(0);
    expect($(root, "#loading").hidden).toBe(true);
  });

  describe("switching to a rewrite that never arrived", () => {
    const tabNamed = (out: HTMLElement, label: string) =>
      [...out.querySelectorAll<HTMLElement>("[role=tab]")].find((t) => t.textContent === label)!;

    it("still shows a placeholder while the check is pending (control)", async () => {
      const { out, part } = await streaming();
      part({ kind: "corrected", value: result.corrected });
      part({ kind: "style", key: "casual", value: result.styles.casual });
      tabNamed(out, "Fun").click();
      expect(out.querySelectorAll(".styles .skeleton")).toHaveLength(1);
    });

    it("makes no placeholder after the stream failed, and keeps received rewrites", async () => {
      const { out, part, fail } = await streaming();
      part({ kind: "corrected", value: result.corrected });
      part({ kind: "style", key: "casual", value: result.styles.casual });
      fail({ kind: "Timeout", message: "No answer for 20 seconds" });
      await flush();
      tabNamed(out, "Fun").click();
      expect(out.querySelectorAll(".skeleton")).toHaveLength(0);
      expect(tabNamed(out, "Fun").getAttribute("aria-selected")).toBe("true");
      tabNamed(out, "Casual").click();
      expect($(out, ".styles .version").textContent).toContain(result.styles.casual);
    });

    it("makes no placeholder after Cancel", async () => {
      const { root, out, part } = await streaming();
      part({ kind: "corrected", value: result.corrected });
      $(root, "#cancel").click();
      tabNamed(out, "Fun").click();
      expect(out.querySelectorAll(".skeleton")).toHaveLength(0);
    });
  });

  it("shows no placeholders after an error when no part arrived", async () => {
    const { out, fail } = await streaming();
    fail({ kind: "Unreachable", message: "m", url: "u" });
    await flush();
    expect(out.children).toHaveLength(0);
  });
});

describe("rewrites as tabs", () => {
  const key = (tab: HTMLElement, k: string) => tab.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
  const tabs = (root: ParentNode) => [...root.querySelectorAll<HTMLElement>("[role=tab]")];
  const selected = (root: ParentNode) => $(root, "[role=tab][aria-selected=true]");
  const tab = (root: ParentNode, label: string) => tabs(root).find((t) => t.textContent === label)!;

  async function shown() {
    const root = await mount();
    await open(root);
    return $(root, "#result");
  }

  it("has four tabs in order, Casual selected, one tabpanel with that rewrite", async () => {
    const out = await shown();
    expect(tabs(out).map((t) => t.textContent)).toEqual(["Casual", "Elegant", "Fun", "Professional"]);
    expect(selected(out).textContent).toBe("Casual");
    expect(tabs(out).map((t) => t.getAttribute("aria-selected"))).toEqual(["true", "false", "false", "false"]);
    expect(tabs(out).map((t) => t.tabIndex)).toEqual([0, -1, -1, -1]);
    expect(out.querySelectorAll("[role=tablist]")).toHaveLength(1);
    const panel = $(out, "[role=tabpanel]");
    expect(panel.textContent).toContain(result.styles.casual);
    expect(panel.id).toBe(selected(out).getAttribute("aria-controls"));
    expect(panel.getAttribute("aria-labelledby")).toBe(selected(out).id);
  });

  it("clicking a tab shows that rewrite, with its Copy and Replace", async () => {
    const out = await shown();
    tab(out, "Fun").click();
    expect(selected(out).textContent).toBe("Fun");
    const panel = $(out, "[role=tabpanel]");
    expect(panel.textContent).toContain(result.styles.fun);
    expect(panel.textContent).not.toContain(result.styles.casual);
    expect(panel.querySelector("button.copy")).toBeTruthy();
    expect(panel.querySelector("button.replace")).toBeTruthy();
    expect(panel.id).toBe(selected(out).getAttribute("aria-controls"));
    expect(tab(out, "Casual").tabIndex).toBe(-1);
    expect(tab(out, "Fun").tabIndex).toBe(0);
  });

  it("arrow keys move the selection and the focus; Home and End go to the ends", async () => {
    const out = await shown();
    document.body.append(out); // focus needs the tabs in the document
    tab(out, "Fun").click();
    key(tab(out, "Fun"), "ArrowRight");
    expect(selected(out).textContent).toBe("Professional");
    expect(document.activeElement).toBe(selected(out));
    expect($(out, "[role=tabpanel]").textContent).toContain(result.styles.professional);
    key(tab(out, "Professional"), "ArrowLeft");
    expect(selected(out).textContent).toBe("Fun");
    key(tab(out, "Fun"), "End");
    expect(selected(out).textContent).toBe("Professional");
    key(tab(out, "Professional"), "Home");
    expect(selected(out).textContent).toBe("Casual");
    key(tab(out, "Casual"), "ArrowLeft"); // wraps
    expect(selected(out).textContent).toBe("Professional");
    key(tab(out, "Professional"), "ArrowRight");
    expect(selected(out).textContent).toBe("Casual");
  });

  it("ignores other keys", async () => {
    const out = await shown();
    key(tab(out, "Casual"), "a");
    expect(selected(out).textContent).toBe("Casual");
  });

  it("keeps the selected tab, and its focus, when a part re-renders the result", async () => {
    let onPart!: (p: Part) => void;
    vi.mocked(ipc.checkText).mockImplementation((_t, cb) => ((onPart = cb!), new Promise(() => {})));
    const root = await mount();
    await open(root);
    const out = $(root, "#result");
    document.body.append(root);
    for (const k of ["casual", "elegant", "fun"] as const) onPart({ kind: "style", key: k, value: result.styles[k] });
    tab(out, "Elegant").focus();
    tab(out, "Elegant").click();
    onPart({ kind: "style", key: "professional", value: result.styles.professional });
    expect(selected(out).textContent).toBe("Elegant");
    expect(document.activeElement).toBe(selected(out));
  });
});

describe("panel look", () => {
  it("has a status bar with the Checking indicator and Cancel, and a primary Check button", async () => {
    const root = await mount();
    const bar = $(root, "#status-bar");
    expect(bar.contains($(root, "#loading"))).toBe(true);
    expect($(root, "#loading .spinner")).toBeTruthy();
    expect($(root, "#loading").textContent).toContain("Checking…");
    expect($(root, "#cancel").classList.contains("btn")).toBe(true);
    expect($(root, "#check").classList.contains("primary")).toBe(true);
    expect($(root, "#check").classList.contains("btn")).toBe(true);
    expect($(root, ".hint").textContent).toMatch(/↩$/);
  });

  it("uses quiet buttons for Copy and Replace, and a tag for the category", async () => {
    const root = await mount();
    await open(root);
    for (const b of root.querySelectorAll("#result button:not([role=tab])")) expect(b.classList.contains("btn")).toBe(true);
    expect($(root, "#result .mistakes .category").classList.contains("tag")).toBe(true);
  });
});

describe("stylesheet", () => {
  // The .hidden property alone is not enough: an author `display` rule can override [hidden].
  const visible = (el: HTMLElement) => getComputedStyle(el).display !== "none";

  it("hides #loading, with Cancel, whenever no request runs", async () => {
    document.head.replaceChildren(Object.assign(document.createElement("style"), { textContent: panelCss }));
    let finish!: (r: CheckResult) => void;
    vi.mocked(ipc.checkText).mockReturnValue(new Promise((r) => (finish = r)));
    const root = await mount();
    expect(visible($(root, "#loading"))).toBe(false); // no selection, nothing running
    await open(root);
    expect(visible($(root, "#loading"))).toBe(true);
    expect(visible($(root, "#cancel"))).toBe(true);
    finish(result);
    await flush();
    expect(visible($(root, "#loading"))).toBe(false); // success
    vi.mocked(ipc.checkText).mockRejectedValue({ kind: "Timeout", message: "m" });
    $(root, "#check").click();
    await flush();
    expect(visible($(root, "#loading"))).toBe(false); // error
    vi.mocked(ipc.checkText).mockReturnValue(new Promise(() => {}));
    $(root, "#check").click();
    await flush();
    $(root, "#cancel").click();
    expect(visible($(root, "#loading"))).toBe(false); // Cancel
  });
});

describe("grab bar and layout", () => {
  it("puts a drag-region grab bar first, and the panel content after it", async () => {
    const root = await mount();
    const grab = root.firstElementChild as HTMLElement;
    expect(grab.id).toBe("grab");
    expect(grab.hasAttribute("data-tauri-drag-region")).toBe(true);
    expect(grab.getAttribute("aria-hidden")).toBe("true");
    const content = $(root, "#content");
    for (const id of ["input", "check", "notice", "loading", "error", "result"]) {
      expect(content.querySelector(`#${id}`)).not.toBeNull();
      expect(grab.querySelector(`#${id}`)).toBeNull();
    }
  });

  it("keeps the grab bar fixed and scrolls the content", () => {
    expect(panelCss).toMatch(/#grab\s*{[^}]*height:\s*20px/);
    expect(panelCss).toMatch(/#content\s*{[^}]*overflow(-y)?:\s*auto/);
    expect(panelCss).toMatch(/#app\s*{[^}]*height:\s*100vh/);
  });
});

describe("errors", () => {
  const cases: Array<[AppError, string, { retry: boolean; settings: boolean }]> = [
    [{ kind: "Unreachable", message: "m", url: settings.base_url }, "Cannot reach http://localhost:8317/v1", { retry: true, settings: false }],
    [{ kind: "Unauthorized", message: "m" }, "API key rejected", { retry: false, settings: true }],
    [{ kind: "NotFound", message: "no such model", model: "gpt-x" }, "no such model (model: gpt-x)", { retry: false, settings: false }],
    [{ kind: "RateLimited", message: "slow", status: 429 }, "Error 429: slow", { retry: true, settings: false }],
    [{ kind: "Server", message: "boom", status: 500 }, "Error 500: boom", { retry: true, settings: false }],
    [{ kind: "BadAnswer", message: "m" }, "The model returned an unreadable answer", { retry: true, settings: false }],
    [{ kind: "Timeout", message: "No answer for 20 seconds" }, "No answer for 20 seconds", { retry: true, settings: false }],
    [{ kind: "TooLong", message: "m" }, "Text is too long (max 4000 characters)", { retry: false, settings: false }],
    [{ kind: "NotConfigured", message: "m" }, "Set the AI endpoint to start checking.", { retry: false, settings: true }],
  ];

  it.each(cases)("%j", async (err, text, buttons) => {
    vi.mocked(ipc.checkText).mockRejectedValue(err);
    const root = await mount();
    await open(root);
    const box = $(root, "#error");
    expect(box.textContent).toContain(text);
    expect(!!box.querySelector("button.retry")).toBe(buttons.retry);
    expect(!!box.querySelector("button.open-settings")).toBe(buttons.settings);
    expect($(root, "#loading").hidden).toBe(true);
    expect(input(root).value).toBe(TEXT);
  });

  it("Retry checks the same text again, and Open Settings opens Settings", async () => {
    vi.mocked(ipc.checkText).mockRejectedValueOnce({ kind: "Timeout", message: "m" });
    const root = await mount();
    await open(root);
    input(root).value = "edited after the error";
    $(root, "#error button.retry").click();
    await flush();
    expect(ipc.checkText).toHaveBeenCalledTimes(2);
    expect(ipc.checkText).toHaveBeenLastCalledWith(TEXT, expect.any(Function));
    expect($(root, "#error").textContent).toBe("");

    vi.mocked(ipc.checkText).mockRejectedValueOnce({ kind: "Unauthorized", message: "m" });
    input(root).value = TEXT;
    $(root, "#check").click();
    await flush();
    $(root, "#error button.open-settings").click();
    expect(ipc.openSettings).toHaveBeenCalledTimes(1);
  });

  it("a new check clears the old error and the old result", async () => {
    vi.mocked(ipc.checkText).mockRejectedValueOnce({ kind: "Timeout", message: "m" });
    const root = await mount();
    await open(root);
    $(root, "#check").click();
    await flush();
    expect($(root, "#error").textContent).toBe("");
    expect($(root, "#result").children.length).toBeGreaterThan(0);
  });
});

describe("Replace buttons", () => {
  it("are shown only when the capture allows Replace", async () => {
    const root = await mount();
    await open(root, captured({ replace_allowed: true }));
    // Corrected, and the one rewrite that is shown.
    expect(root.querySelectorAll("#result button.replace")).toHaveLength(2);
    await open(root, captured({ replace_allowed: false }));
    expect(root.querySelectorAll("#result button.replace")).toHaveLength(0);
    expect(root.querySelectorAll("#result button.copy")).toHaveLength(2);
  });

  it("call onReplace with that version's text", () => {
    const onReplace = vi.fn();
    const onCopy = vi.fn();
    const box = document.createElement("div");
    renderResult(box, result, { allowReplace: true, original: TEXT, onCopy, onReplace });
    [...box.querySelectorAll<HTMLElement>("[role=tab]")].find((t) => t.textContent === "Elegant")!.click();
    const panel = $(box, "[role=tabpanel]");
    $(panel, "button.replace").click();
    $(panel, "button.copy").click();
    expect(onReplace).toHaveBeenCalledWith(result.styles.elegant);
    expect(onCopy).toHaveBeenCalledWith(result.styles.elegant);
  });
});

describe("text from the model is never parsed as HTML", () => {
  it("shows markup literally", async () => {
    vi.mocked(ipc.checkText).mockResolvedValue({ ...result, corrected: "<img src=x onerror=alert(1)>" });
    const root = await mount();
    await open(root);
    expect(root.querySelector("#result img")).toBeNull();
    expect($(root, "#result .corrected").textContent).toContain("<img src=x");
  });
});
