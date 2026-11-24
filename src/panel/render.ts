import { segments } from "./highlight";
import { STYLE_KEYS } from "../types";
import type { CheckResult } from "../types";

export interface RenderOptions {
  allowReplace: boolean;
  /** The text that was checked; the mistakes' offsets refer to it. */
  original: string;
  /** Explanation languages in display order. Default: the order in each answer. */
  languages?: string[];
  /** Rejects when the copy failed; the caller shows why, the button then does not say "Copied". */
  onCopy?: (text: string) => void | Promise<void>;
  onReplace?: (text: string) => void;
}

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
  const b = el("button", label, className);
  b.addEventListener("click", () => onClick?.());
  return b;
}

/** A Copy button that reads "Copied" for 2 s once `copy` has worked. */
function copyButton(copy: () => void | Promise<void>): HTMLElement {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const b = button("Copy", "copy", async () => {
    try {
      await copy();
    } catch {
      return; // the caller reports the failure
    }
    b.textContent = "Copied";
    clearTimeout(timer);
    timer = setTimeout(() => (b.textContent = "Copy"), COPIED_MS);
  });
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

export function renderResult(container: HTMLElement, result: CheckResult, opts: RenderOptions): void {
  const version = (label: string, text: string) => {
    const row = el("div", "", "version");
    row.append(el("strong", label), " ", el("span", text, "version-text"), " ");
    row.append(copyButton(() => opts.onCopy?.(text)));
    if (opts.allowReplace) row.append(button("Replace", "replace", () => opts.onReplace?.(text)));
    return row;
  };

  const marks = new Map<number, HTMLElement>();
  const original = el("p", "", "original-text");
  for (const seg of segments(opts.original, result.mistakes)) {
    if (seg.mistakeIndex === null) {
      original.append(seg.text);
    } else {
      const mark = el("mark", seg.text, "mistake");
      marks.set(seg.mistakeIndex, mark);
      original.append(mark);
    }
  }

  const mistakes = el("section", "", "mistakes");
  if (result.mistakes.length === 0) {
    mistakes.append(el("p", "No mistakes found", "none"));
  } else {
    const list = el("ul");
    result.mistakes.forEach((m, i) => {
      const item = el("li");
      item.append(el("span", m.wrong, "wrong"), " → ", el("span", m.fix, "fix"), " ", el("span", m.category, "category"));
      item.append(...explanations(m.explanations, opts.languages));
      link(item, marks.get(i));
      const mark = marks.get(i);
      if (mark) link(mark, item);
      list.append(item);
    });
    mistakes.append(list);
  }

  const corrected = el("div", "", "corrected");
  corrected.append(version("Corrected", result.corrected));
  const styles = el("div", "", "styles");
  styles.append(...STYLE_KEYS.map((k) => version(STYLE_LABELS[k], result.styles[k])));

  const suggestions = el("section", "", "suggestions");
  suggestions.append(el("h3", "Suggestions"));
  for (const s of result.suggestions) {
    const tip = el("div", "", "suggestion");
    tip.append(el("strong", s.title, "title"), el("p", s.example, "example"), ...explanations(s.explanations, opts.languages));
    suggestions.append(tip);
  }

  container.replaceChildren(
    el("p", `Detected language: ${result.detected_language}`, "detected-language"),
    original,
    mistakes,
    corrected,
    styles,
    suggestions,
  );
}
