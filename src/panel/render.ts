import { STYLE_KEYS } from "../types";
import type { CheckResult } from "../types";

export interface RenderOptions {
  allowReplace: boolean;
  onCopy?: (text: string) => void;
  onReplace?: (text: string) => void;
}

const STYLE_LABELS = { casual: "Casual", elegant: "Elegant", fun: "Fun", professional: "Professional" } as const;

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

// Minimal body for the History detail view; Task 7 replaces it with the full panel layout.
export function renderResult(container: HTMLElement, result: CheckResult, opts: RenderOptions): void {
  const version = (label: string, text: string) => {
    const row = el("div", "", "version");
    row.append(el("strong", label), " ", el("span", text, "version-text"), " ");
    row.append(button("Copy", "copy", () => opts.onCopy?.(text)));
    if (opts.allowReplace) row.append(button("Replace", "replace", () => opts.onReplace?.(text)));
    return row;
  };

  const mistakes = el("ul", "", "mistakes");
  for (const m of result.mistakes) {
    const li = el("li", `${m.wrong} → ${m.fix} (${m.category})`);
    for (const [lang, text] of Object.entries(m.explanations)) li.append(el("div", `${lang}: ${text}`));
    mistakes.append(li);
  }

  container.replaceChildren(
    el("p", result.detected_language, "detected-language"),
    mistakes,
    version("Corrected", result.corrected),
    ...STYLE_KEYS.map((k) => version(STYLE_LABELS[k], result.styles[k])),
  );
}
