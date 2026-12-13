import "../shared/theme.css";
import "../shared/result.css";
import "./history.css";
import { copyText, historyClear, historyDelete, historyGet, historyList } from "../ipc";
import { renderResult } from "../panel/render";
import type { AppError, HistorySummary } from "../types";

const SEARCH_DELAY_MS = 200;

const errorText = (e: unknown) => (e as Partial<AppError>).message ?? String(e);

function row(h: HistorySummary): HTMLLIElement {
  const li = document.createElement("li");
  li.dataset.id = String(h.id);
  const open = document.createElement("button");
  open.className = "open";
  const part = (cls: string, text: string) => {
    const s = document.createElement("span");
    s.className = cls;
    s.textContent = text;
    return s;
  };
  const meta = document.createElement("span");
  meta.className = "meta";
  meta.append(
    part("date", new Date(h.created_at).toLocaleString()),
    part("language", h.detected_language),
    part("count", `${h.mistake_count} ${h.mistake_count === 1 ? "mistake" : "mistakes"}`),
  );
  open.append(part("first-line", h.first_line), meta);
  const del = document.createElement("button");
  del.className = "delete btn";
  del.textContent = "Delete";
  li.append(open, del);
  return li;
}

export async function initHistory(root: HTMLElement): Promise<void> {
  root.innerHTML = `
    <div class="toolbar">
      <input id="search" type="search" placeholder="Search your texts">
      <button id="clear_all" class="btn">Clear all</button>
    </div>
    <p id="error" role="alert"></p>
    <ul id="list"></ul>
    <div id="detail"></div>`;
  const $ = <T extends HTMLElement>(sel: string) => root.querySelector<T>(sel)!;
  const list = $<HTMLUListElement>("#list");
  const error = $("#error");
  const detail = $("#detail");
  const searchBox = $<HTMLInputElement>("#search");
  let openId: number | null = null;
  let latest = 0; // only the newest request may update the list

  const fail = (e: unknown) => {
    error.textContent = errorText(e);
    list.hidden = true;
  };

  const refresh = async () => {
    const mine = ++latest;
    try {
      const items = await historyList(searchBox.value);
      if (mine !== latest) return;
      error.textContent = "";
      list.hidden = false;
      list.replaceChildren(...items.map(row));
    } catch (e) {
      if (mine === latest) fail(e);
    }
  };

  const closeDetail = () => {
    openId = null;
    detail.replaceChildren();
  };

  let timer: ReturnType<typeof setTimeout> | undefined;
  searchBox.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(refresh, SEARCH_DELAY_MS);
  });

  list.addEventListener("click", async (ev) => {
    const target = ev.target as HTMLElement;
    const li = target.closest<HTMLElement>("li");
    if (!li) return;
    const id = Number(li.dataset.id);
    try {
      if (target.closest(".delete")) {
        await historyDelete(id);
        if (openId === id) closeDetail();
        await refresh();
      } else if (target.closest(".open")) {
        const entry = await historyGet(id);
        if (!entry) return refresh(); // gone since the list was drawn
        openId = id;
        const result = document.createElement("div");
        renderResult(result, entry.result, {
          allowReplace: false,
          original: entry.original,
          languages: entry.explanation_languages,
          onCopy: (text) =>
            copyText(text).catch((e) => {
              error.textContent = errorText(e); // keeps the list: only the copy failed
              throw e;
            }),
        });
        const heading = document.createElement("h2");
        heading.className = "label";
        heading.textContent = "Entry";
        detail.replaceChildren(heading, result);
      }
    } catch (e) {
      fail(e);
    }
  });

  $("#clear_all").addEventListener("click", async () => {
    if (!confirm("Delete all history? This cannot be undone.")) return;
    try {
      await historyClear();
      closeDetail();
      await refresh();
    } catch (e) {
      fail(e);
    }
  });

  // The window is created hidden at startup and only hidden/shown afterwards,
  // so reload whenever it is shown or focused again (keeps the active search).
  const reload = () => {
    if (root.isConnected && document.visibilityState !== "hidden") void refresh();
  };
  window.addEventListener("focus", reload);
  document.addEventListener("visibilitychange", reload);

  await refresh();
}

const app = document.getElementById("app");
if (app) void initHistory(app);
