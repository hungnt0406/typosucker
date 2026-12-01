import "../shared/theme.css";
import "./settings.css";
import { getSettings, saveSettings, testConnection } from "../ipc";
import { LANGUAGES } from "../shared/languages";
import type { AppError, Settings } from "../types";

const KEYRING_WARNING = "The key cannot be saved on this system; it is kept until you quit.";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

function errorText(e: unknown): string {
  const err = e as Partial<AppError>;
  if (err.kind === "Keyring") return KEYRING_WARNING;
  return err.message ?? String(e);
}

export async function initSettings(root: HTMLElement, search: string): Promise<void> {
  const view = await getSettings();
  // Order of choice, so explanations come out in the order the owner picked.
  let languages = [...view.explanation_languages];

  const note = new URLSearchParams(search).has("notConfigured")
    ? `<p id="note" class="note">Set the AI endpoint to start checking.</p>`
    : "";
  root.innerHTML = `
    ${note}
    <section>
      <h2 class="label">Connection</h2>
      <label>Base URL <input id="base_url" type="text" placeholder="http://localhost:8317/v1" value="${esc(view.base_url)}"></label>
      <label>API key <input id="api_key" type="password" autocomplete="off" placeholder="${view.has_key ? "saved" : "optional"}"></label>
      <label id="clear_key_label" class="inline"><input id="clear_key" type="checkbox"> Remove the saved key</label>
      <label>Model <input id="model" type="text" value="${esc(view.model)}"></label>
    </section>
    <section>
      <h2 class="label">Explanations</h2>
      <p class="hint">Explain in one or two languages.</p>
      <div class="languages">${LANGUAGES.map(
        (l) => `<label class="inline"><input type="checkbox" name="language" value="${esc(l)}"> ${esc(l)}</label>`,
      ).join("")}</div>
    </section>
    <section>
      <h2 class="label">Shortcut</h2>
      <label>Hotkey <input id="hotkey" type="text" value="${esc(view.hotkey)}"></label>
    </section>
    <section>
      <h2 class="label">History</h2>
      <label class="inline"><input id="save_history" type="checkbox" ${view.save_history ? "checked" : ""}> Save history</label>
    </section>
    <div class="buttons"><button id="test" class="btn">Test connection</button> <button id="save" class="btn primary">Save</button></div>
    <p id="status" role="status"></p>`;

  const $ = <T extends HTMLElement = HTMLInputElement>(sel: string) => root.querySelector<T>(sel)!;
  const boxes = [...root.querySelectorAll<HTMLInputElement>("input[name=language]")];
  const status = $<HTMLElement>("#status");
  const say = (text: string, failed = false) => {
    status.textContent = text;
    status.classList.toggle("error", failed);
  };

  const syncBoxes = () => {
    for (const b of boxes) {
      b.checked = languages.includes(b.value);
      b.disabled = !b.checked && languages.length >= 2;
    }
  };
  for (const b of boxes) {
    b.addEventListener("change", () => {
      languages = b.checked ? [...languages, b.value] : languages.filter((l) => l !== b.value);
      syncBoxes();
    });
  }
  syncBoxes();

  const form = (): Settings => ({
    base_url: $("#base_url").value.trim(),
    model: $("#model").value.trim(),
    explanation_languages: languages,
    hotkey: $("#hotkey").value.trim(),
    save_history: $("#save_history").checked,
  });
  const typedKey = () => $("#api_key").value || null;

  // The key field and the removal control follow what the backend holds.
  const showKeyState = (hasKey: boolean) => {
    $("#api_key").placeholder = hasKey ? "saved" : "optional";
    $<HTMLElement>("#clear_key_label").hidden = !hasKey;
    $("#clear_key").checked = false;
  };
  showKeyState(view.has_key);

  $("#save").addEventListener("click", async () => {
    // Either way the key part was handled (stored, or kept in memory after a keyring error).
    let keyHandled = true;
    try {
      await saveSettings(form(), typedKey(), $("#clear_key").checked);
      say("Saved");
    } catch (e) {
      say(errorText(e), true);
      keyHandled = (e as Partial<AppError>).kind === "Keyring";
    }
    if (!keyHandled) return;
    $("#api_key").value = "";
    try {
      showKeyState((await getSettings()).has_key);
    } catch {
      // keep the previous key state; the save result is already shown
    }
  });

  $("#test").addEventListener("click", async () => {
    say("Testing...");
    try {
      await testConnection(form(), typedKey());
      say("Connected");
    } catch (e) {
      say(errorText(e), true);
    }
  });
}

const app = document.getElementById("app");
if (app) void initSettings(app, location.search);
