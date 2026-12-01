import "../shared/theme.css";
import "../shared/result.css";
import "./panel.css";
import {
  cancelCheck,
  checkText,
  copyText,
  currentCapture,
  getSettings,
  hidePanel,
  onPanelNotice,
  onPanelOpen,
  openAccessibilitySettings,
  openSettings,
  replaceText,
} from "../ipc";
import { errorMessage } from "../shared/errors";
import type { AppError, Captured, StyleKey } from "../types";
import { applyPart, emptyPartial, renderPartial, renderResult, type PartialResult } from "./render";

// A second initPanel (hot reload, tests) must not leave the first one's listeners behind.
let previous: AbortController | undefined;

const asAppError = (e: unknown): AppError =>
  typeof e === "object" && e !== null && "kind" in e ? (e as AppError) : { kind: "Other", message: String(e) };

function button(label: string, className: string, onClick: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = `${className} btn`;
  b.textContent = label;
  b.addEventListener("click", onClick);
  return b;
}

export async function initPanel(root: HTMLElement): Promise<void> {
  previous?.abort();
  const life = (previous = new AbortController());

  root.innerHTML = `
    <div id="grab" data-tauri-drag-region aria-hidden="true"><span class="grip" data-tauri-drag-region></span></div>
    <div id="content">
      <div id="status-bar"><div id="loading" hidden><span class="spinner" aria-hidden="true"></span><span>Checking…</span><button id="cancel" class="btn">Cancel</button></div></div>
      <textarea id="input" placeholder="Type or paste text to check" rows="4"></textarea>
      <div class="buttons"><span class="hint">${/mac/i.test(navigator.platform) ? "⌘↩" : "Ctrl+↩"}</span><button id="check" class="btn primary">Check</button></div>
      <div id="notice" role="status"></div>
      <div id="error" role="alert"></div>
      <div id="result"></div>
    </div>`;
  const $ = <T extends HTMLElement>(sel: string) => root.querySelector<T>(sel)!;
  const input = $<HTMLTextAreaElement>("#input");
  const notice = $("#notice");
  const loading = $("#loading");
  const error = $("#error");
  const result = $("#result");

  let captured: Captured | null = null;
  let latest = 0; // only the newest request may update the panel
  let opened = false;
  let gotParts = false; // the running check has shown at least one part
  let stopped = false; // the latest check has failed or been cancelled

  /** The message and buttons for an error, in `box`. */
  const showError = (box: HTMLElement, err: AppError, ctx: { baseUrl: string; model: string }, retry?: () => void) => {
    const view = errorMessage(err, ctx);
    const text = document.createElement("span");
    text.textContent = view.text;
    box.replaceChildren(text);
    if (view.retry && retry) box.append(" ", button("Retry", "retry", retry));
    if (view.openSettings) box.append(" ", button("Open Settings", "open-settings", () => void openSettings()));
    if (err.kind === "Accessibility") {
      box.append(" ", button("Open System Settings", "open-accessibility", () => void openAccessibilitySettings()));
    }
  };

  /** A Copy or Replace error goes in the notice. */
  const report = (e: unknown) => showError(notice, asAppError(e), { baseUrl: "", model: "" });

  /** Ends the placeholders of a check that stopped: parts already shown stay, otherwise the result clears. */
  const settle = () => {
    stopped = true; // a rewrite tab opened later must not make a new placeholder
    if (gotParts) result.querySelectorAll(".skeleton").forEach((n) => n.remove());
    else result.replaceChildren();
  };

  const run = async (text: string) => {
    const mine = ++latest;
    error.replaceChildren();
    result.replaceChildren();
    loading.hidden = false;
    let partial: PartialResult = emptyPartial();
    gotParts = false;
    stopped = false;
    let ctx = { baseUrl: "", model: "" };
    try {
      const settings = await getSettings();
      ctx = { baseUrl: settings.base_url, model: settings.model };
      if (mine !== latest) return; // cancelled or replaced while Settings loaded: send nothing
      const opts = {
        allowReplace: captured?.replace_allowed ?? false,
        original: text,
        stopped: () => stopped,
        languages: settings.explanation_languages,
        copyFeedback: new Map(), // per check: "Copied" survives parts and the final render, not a new check
        tabState: { selected: "casual" } as { selected: StyleKey }, // per check: the picked rewrite tab survives parts too
        onCopy: (version: string) =>
          copyText(version).catch((e) => {
            report(e);
            throw e; // so the button does not say "Copied"
          }),
        onReplace: (version: string) => {
          if (!loading.hidden) cancel(); // Replace closes the panel: stop the check first
          void replaceText(version).catch(report);
        },
      };
      renderPartial(result, partial, opts);
      const answer = await checkText(text, (part) => {
        if (mine !== latest) return;
        partial = applyPart(partial, part);
        gotParts = part.kind !== "reset";
        renderPartial(result, partial, opts);
      });
      if (mine !== latest) return;
      renderResult(result, answer, opts);
    } catch (e) {
      if (mine !== latest) return;
      settle();
      const err = asAppError(e);
      if (err.kind !== "Cancelled") showError(error, err, ctx, () => void run(text));
    }
    loading.hidden = true;
  };

  const check = () => {
    const text = input.value.trim();
    if (text) void run(text);
  };

  const cancel = () => {
    latest++;
    loading.hidden = true;
    settle();
    void cancelCheck();
  };

  const open = (c: Captured) => {
    opened = true;
    captured = c;
    if (!loading.hidden) cancel();
    notice.replaceChildren();
    error.replaceChildren();
    result.replaceChildren();
    input.value = c.text;
    if (c.too_long) {
      showError(error, { kind: "TooLong", message: "" }, { baseUrl: "", model: "" });
    } else if (c.text.trim()) {
      check();
    } else {
      input.focus();
    }
  };

  $("#check").addEventListener("click", check);
  $("#cancel").addEventListener("click", cancel);
  document.addEventListener(
    "keydown",
    (ev) => {
      if (ev.key === "Escape") void hidePanel();
      else if (ev.key === "Enter" && (ev.metaKey || ev.ctrlKey)) check();
    },
    { signal: life.signal },
  );

  const unlisten = await Promise.all([
    onPanelOpen(open),
    onPanelNotice((err) => showError(notice, err, { baseUrl: "", model: "" })),
  ]);
  life.signal.addEventListener("abort", () => unlisten.forEach((f) => f()));

  // The open event is lost if it was sent before this page ran.
  const early = await currentCapture();
  if (early && !opened) open(early);
}

const app = document.getElementById("app");
if (app) void initPanel(app);
