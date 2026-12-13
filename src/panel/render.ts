import { segments } from "./highlight";
import { STYLE_KEYS } from "../types";
import type { CheckResult, Mistake, Part, StyleKey, Styles, Suggestion } from "../types";

export interface RenderOptions {
  allowReplace: boolean;
  /** The text that was checked; the mistakes' offsets refer to it. */
  original: string;
  /** Explanation languages in display order. Default: the order in each answer. */
  languages?: string[];
  /** Rejects when the copy failed; the caller shows why, the button then does not say "Copied". */
  onCopy?: (text: string) => void | Promise<void>;
  onReplace?: (text: string) => void;
  /** Keeps "Copied" across re-renders of one check. Pass a new Map per check. Default: no carry-over. */
  copyFeedback?: CopyFeedback;
  /** Keeps the selected rewrite tab across re-renders of one check. Pass a new object per check. Default: Casual each time. */
  tabState?: { selected: StyleKey };
  /** True once the check has stopped (error or Cancel): a rewrite that has not arrived never will, so no placeholder. Read on each tab switch. */
  stopped?: () => boolean;
}

/** Per version key: what was copied, when "Copied" ends, and the button that shows it now. */
export type CopyFeedback = Map<string, { text: string; until: number; button?: HTMLElement; timer?: ReturnType<typeof setTimeout> }>;

/** FR-030: how long a Copy button says "Copied". */
const COPIED_MS = 2000;

const STYLE_LABELS = { casual: "Casual", elegant: "Elegant", fun: "Fun", professional: "Professional" } as const;

// Everything is built with textContent: the text comes from a model.
function el(tag: string, text = "", className = ""): HTMLElement {
  const node = document.createElement(tag);
  node.textContent = text;
  if (className) node.className = className;
  return node;
}

function button(label: string, className: string, onClick?: () => void): HTMLElement {
  const b = el("button", label, `${className} btn`);
  b.addEventListener("click", () => onClick?.());
  return b;
}

/**
 * A Copy button that reads "Copied" for 2 s once `copy` has worked. The state lives in `feedback`
 * (one entry per version `key`), so a re-render shows the rest of the 2 s on the new button.
 * It is kept only while the version's text is the same.
 */
function copyButton(key: string, text: string, copy: () => void | Promise<void>, feedback: CopyFeedback): HTMLElement {
  let s = feedback.get(key);
  if (s?.text !== text) {
    clearTimeout(s?.timer);
    s = { text, until: 0 };
    feedback.set(key, s);
  }
  const state = s;
  const show = () => {
    clearTimeout(state.timer);
    const left = state.until - Date.now();
    if (left <= 0) return;
    const live = state.button!; // the newest button for this version
    live.textContent = "Copied";
    state.timer = setTimeout(() => (live.textContent = "Copy"), left);
  };
  const b = button("Copy", "copy", async () => {
    try {
      await copy();
    } catch {
      return; // the caller reports the failure
    }
    state.until = Date.now() + COPIED_MS;
    show();
  });
  state.button = b;
  show();
  return b;
}

/** One block per language: the chosen order first, then any other language the answer has. */
function explanations(byLanguage: Record<string, string>, languages: string[] = []): HTMLElement[] {
  return [...new Set([...languages, ...Object.keys(byLanguage)])]
    .filter((lang) => byLanguage[lang])
    .map((lang) => {
      const block = el("div", "", "explanation");
      block.append(el("strong", lang), " ", el("span", byLanguage[lang]));
      return block;
    });
}

/** Hovering or clicking one element highlights the other and scrolls it into view. */
function link(a: HTMLElement, b: HTMLElement | undefined) {
  if (!b) return;
  const toggle = (on: boolean) => b.classList.toggle("active", on);
  a.addEventListener("mouseenter", () => toggle(true));
  a.addEventListener("mouseleave", () => toggle(false));
  a.addEventListener("click", () => b.scrollIntoView?.({ block: "nearest" }));
}

/** What has arrived of a streamed answer. Arrays are indexed by the part's `index`; gaps are `undefined`. */
export interface PartialResult {
  detected_language?: string;
  mistakes: (Mistake | undefined)[];
  corrected?: string;
  styles: Partial<Styles>;
  suggestions: (Suggestion | undefined)[];
}

export const emptyPartial = (): PartialResult => ({ mistakes: [], styles: {}, suggestions: [] });

const withAt = <T>(list: (T | undefined)[], index: number, item: T) => {
  const copy = [...list];
  copy[index] = item;
  return copy;
};

export function applyPart(p: PartialResult, part: Part): PartialResult {
  switch (part.kind) {
    case "language":
      return { ...p, detected_language: part.value };
    case "mistake":
      return { ...p, mistakes: withAt(p.mistakes, part.index, part.mistake) };
    case "corrected":
      return { ...p, corrected: part.value };
    case "style":
      return { ...p, styles: { ...p.styles, [part.key]: part.value } };
    case "suggestion":
      return { ...p, suggestions: withAt(p.suggestions, part.index, part.suggestion) };
    case "reset":
      return emptyPartial();
  }
}

const skeleton = () => {
  const bar = el("div", "", "skeleton");
  bar.setAttribute("aria-hidden", "true");
  return bar;
};

/** One builder for both views: `done` is true for a final result, false while parts are still arriving. */
function build(container: HTMLElement, r: PartialResult, opts: RenderOptions, done: boolean): void {
  const feedback = opts.copyFeedback ?? new Map();
  const tabState = opts.tabState ?? { selected: "casual" };

  /** The pieces of one version: its label (hidden, the section label says it), the text, Copy and Replace. */
  const versionParts = (key: string, label: string, text: string) => {
    const name = el("strong", label);
    name.hidden = true;
    const parts = [name, el("span", text, "version-text"), copyButton(key, text, () => opts.onCopy?.(text), feedback)];
    if (opts.allowReplace) parts.push(button("Replace", "replace", () => opts.onReplace?.(text)));
    return parts;
  };

  const found = r.mistakes.filter((m): m is Mistake => m !== undefined);

  const marks = new Map<number, HTMLElement>();
  const originalText = el("p", "", "original-text");
  for (const seg of segments(opts.original, found)) {
    if (seg.mistakeIndex === null) {
      originalText.append(seg.text);
    } else {
      const mark = el("mark", seg.text, "mistake");
      marks.set(seg.mistakeIndex, mark);
      originalText.append(mark);
    }
  }
  const original = el("section", "", "original");
  const originalLabel = el("h3", "", "label");
  originalLabel.append("Original");
  if (r.detected_language !== undefined) originalLabel.append(" ", el("span", r.detected_language, "tag detected-language"));
  original.append(originalLabel, originalText);

  // Mistakes come before `corrected` in the answer, so until it arrives more may follow.
  const mistakesDone = done || r.corrected !== undefined;
  const mistakes = el("section", "", "mistakes");
  mistakes.append(el("h3", "Mistakes", "label"));
  if (found.length === 0 && mistakesDone) {
    mistakes.append(el("p", "No mistakes found", "none"));
  } else if (found.length > 0) {
    const list = el("ul");
    found.forEach((m, i) => {
      const item = el("li");
      item.append(el("span", m.wrong, "wrong"), " → ", el("span", m.fix, "fix"), " ", el("span", m.category, "category tag"));
      item.append(...explanations(m.explanations, opts.languages));
      link(item, marks.get(i));
      const mark = marks.get(i);
      if (mark) link(mark, item);
      list.append(item);
    });
    mistakes.append(list);
  }
  if (!mistakesDone) mistakes.append(skeleton());

  const corrected = el("section", "", "corrected");
  corrected.append(el("h3", "Corrected", "label"));
  if (r.corrected === undefined) {
    corrected.append(skeleton());
  } else {
    const row = el("div", "", "version");
    row.append(...versionParts("corrected", "Corrected", r.corrected));
    corrected.append(row);
  }

  const styles = stylesSection(r.styles, tabState, versionParts, opts.stopped ?? (() => false));

  const suggestions = el("section", "", "suggestions");
  suggestions.append(el("h3", "Suggestions", "label"));
  for (const s of r.suggestions) {
    if (!s) continue;
    const tip = el("div", "", "suggestion");
    tip.append(el("strong", s.title, "title"), el("p", s.example, "example"), ...explanations(s.explanations, opts.languages));
    suggestions.append(tip);
  }
  if (!done) suggestions.append(skeleton());

  // A re-render replaces the tabs: keep the keyboard focus on the same one.
  const focused = container.contains(document.activeElement) ? document.activeElement : null;
  const focusedTab = focused instanceof HTMLElement && focused.getAttribute("role") === "tab" ? focused.dataset.key : undefined;

  container.replaceChildren(original, mistakes, corrected, styles, suggestions);

  if (focusedTab) container.querySelector<HTMLElement>(`[role="tab"][data-key="${focusedTab}"]`)?.focus();
}

/** FR-027: the four rewrites as ARIA tabs, one visible at a time. A rewrite that has not arrived shows a placeholder. */
function stylesSection(
  texts: Partial<Styles>,
  state: { selected: StyleKey },
  versionParts: (key: string, label: string, text: string) => HTMLElement[],
  stopped: () => boolean,
): HTMLElement {
  const section = el("section", "", "styles");
  section.append(el("h3", "Rewrites", "label"));

  const list = el("div");
  list.setAttribute("role", "tablist");
  list.setAttribute("aria-label", "Rewrites");
  const panel = el("div");
  panel.id = "rewrite-panel";
  panel.setAttribute("role", "tabpanel");

  const tabs = new Map<StyleKey, HTMLElement>();
  for (const key of STYLE_KEYS) {
    const tab = el("button", STYLE_LABELS[key]);
    tab.id = `rewrite-tab-${key}`;
    tab.dataset.key = key;
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", panel.id);
    tab.addEventListener("click", () => select(key));
    tabs.set(key, tab);
    list.append(tab);
  }

  function select(key: StyleKey, focus = false) {
    state.selected = key;
    for (const [k, tab] of tabs) {
      tab.setAttribute("aria-selected", String(k === key));
      tab.tabIndex = k === key ? 0 : -1;
    }
    panel.setAttribute("aria-labelledby", `rewrite-tab-${key}`);
    const text = texts[key];
    panel.className = text === undefined ? "" : "version";
    panel.replaceChildren(
      ...(text !== undefined ? versionParts(key, STYLE_LABELS[key], text) : stopped() ? [] : [skeleton()]),
    );
    if (focus) tabs.get(key)!.focus();
  }

  list.addEventListener("keydown", (ev) => {
    const from = STYLE_KEYS.indexOf((ev.target as HTMLElement).dataset.key as StyleKey);
    const last = STYLE_KEYS.length - 1;
    const to =
      ev.key === "ArrowRight" ? (from + 1) % STYLE_KEYS.length
      : ev.key === "ArrowLeft" ? (from + last) % STYLE_KEYS.length
      : ev.key === "Home" ? 0
      : ev.key === "End" ? last
      : -1;
    if (from < 0 || to < 0) return;
    ev.preventDefault();
    select(STYLE_KEYS[to], true);
  });

  select(state.selected);
  section.append(list, panel);
  return section;
}

/** Renders what has arrived; sections still missing show `.skeleton` placeholders. */
export function renderPartial(container: HTMLElement, partial: PartialResult, opts: RenderOptions): void {
  build(container, partial, opts, false);
}

export function renderResult(container: HTMLElement, result: CheckResult, opts: RenderOptions): void {
  build(container, result, opts, true);
}
