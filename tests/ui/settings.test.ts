import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SettingsView } from "../../src/types";

vi.mock("../../src/ipc", () => ({
  getSettings: vi.fn(),
  saveSettings: vi.fn(),
  testConnection: vi.fn(),
}));

import * as ipc from "../../src/ipc";
import { LANGUAGES } from "../../src/shared/languages";
import { initSettings } from "../../src/settings/settings";

const view: SettingsView = {
  base_url: "http://localhost:8317/v1",
  model: "gpt-x",
  explanation_languages: ["Vietnamese", "English"],
  hotkey: "Control+Alt+G",
  save_history: true,
  has_key: false,
};

async function mount(v: Partial<SettingsView> = {}, search = ""): Promise<HTMLElement> {
  vi.mocked(ipc.getSettings).mockResolvedValue({ ...view, ...v });
  const root = document.createElement("div");
  document.body.replaceChildren(root);
  await initSettings(root, search);
  return root;
}

const input = (root: HTMLElement, sel: string) => root.querySelector<HTMLInputElement>(sel)!;
const click = async (root: HTMLElement, sel: string) => {
  input(root, sel).click();
  await new Promise((r) => setTimeout(r, 0)); // let the async handler settle
};
const checked = (root: HTMLElement) =>
  [...root.querySelectorAll<HTMLInputElement>("input[name=language]:checked")].map((i) => i.value);

beforeEach(() => {
  vi.resetAllMocks();
});

describe("settings window", () => {
  it("lists at least 20 languages including the required ones", () => {
    expect(LANGUAGES.length).toBeGreaterThanOrEqual(20);
    for (const l of ["English", "Vietnamese", "Japanese", "Chinese (Simplified)", "Swedish"]) {
      expect(LANGUAGES).toContain(l);
    }
  });

  it("shows the loaded values", async () => {
    const root = await mount();
    expect(input(root, "#base_url").value).toBe("http://localhost:8317/v1");
    expect(input(root, "#model").value).toBe("gpt-x");
    expect(input(root, "#hotkey").value).toBe("Control+Alt+G");
    expect(input(root, "#save_history").checked).toBe(true);
    expect(checked(root).sort()).toEqual(["English", "Vietnamese"]);
  });

  it("uses the localhost CLIProxyAPI address as the base URL placeholder", async () => {
    const root = await mount({ base_url: "" });
    expect(input(root, "#base_url").placeholder).toBe("http://localhost:8317/v1");
  });

  it("has an empty password field that says 'saved' when a key exists", async () => {
    const saved = await mount({ has_key: true });
    expect(input(saved, "#api_key").type).toBe("password");
    expect(input(saved, "#api_key").value).toBe("");
    expect(input(saved, "#api_key").placeholder).toBe("saved");
    const none = await mount({ has_key: false });
    expect(input(none, "#api_key").placeholder).not.toBe("saved");
  });

  it("disables the other languages once two are chosen", async () => {
    const root = await mount({ explanation_languages: ["English"] });
    const box = (l: string) => input(root, `input[name=language][value="${l}"]`);
    expect(box("Japanese").disabled).toBe(false);
    box("Japanese").click();
    expect(box("Korean").disabled).toBe(true);
    expect(box("Japanese").disabled).toBe(false); // chosen ones stay clickable
    box("Japanese").click();
    expect(box("Korean").disabled).toBe(false);
  });

  it("saves the form values", async () => {
    vi.mocked(ipc.saveSettings).mockResolvedValue(undefined);
    const root = await mount({ has_key: true });
    input(root, "#base_url").value = "http://example/v1";
    input(root, "#model").value = "m2";
    input(root, "#hotkey").value = "Control+Shift+K";
    input(root, "#save_history").checked = false;
    input(root, "#api_key").value = "sk-new";
    input(root, "input[name=language][value=English]").click(); // leaves Vietnamese only
    await click(root, "#save");
    expect(ipc.saveSettings).toHaveBeenCalledWith(
      {
        base_url: "http://example/v1",
        model: "m2",
        explanation_languages: ["Vietnamese"],
        hotkey: "Control+Shift+K",
        save_history: false,
      },
      "sk-new",
      false,
    );
  });

  it("sends no key and clear_key when the user removes the saved key", async () => {
    vi.mocked(ipc.saveSettings).mockResolvedValue(undefined);
    const root = await mount({ has_key: true });
    input(root, "#clear_key").checked = true;
    await click(root, "#save");
    expect(vi.mocked(ipc.saveSettings).mock.calls[0].slice(1)).toEqual([null, true]);
  });

  // A fake backend with the same key rules as `SettingsStore::save_with_key`:
  // an explicit removal wins over a typed key.
  function fakeBackend(hasKey: boolean) {
    const state = { hasKey };
    vi.mocked(ipc.getSettings).mockImplementation(async () => ({ ...view, has_key: state.hasKey }));
    vi.mocked(ipc.saveSettings).mockImplementation(async (_s, key, clear) => {
      if (clear) state.hasKey = false;
      else if (key) state.hasKey = true;
    });
    return state;
  }
  const status = (root: HTMLElement) => root.querySelector("#status")!.textContent;
  const removeControlShown = (root: HTMLElement) => !input(root, "#clear_key").closest("label")!.hidden;

  it("replace, save, remove, save: the typed key is gone after the first save and the removal works", async () => {
    const root = await mount({ has_key: true });
    const state = fakeBackend(true);
    input(root, "#api_key").value = "sk-replacement";
    await click(root, "#save");
    expect(status(root)).toBe("Saved");
    expect(input(root, "#api_key").value).toBe("");
    expect(state.hasKey).toBe(true);

    input(root, "#clear_key").checked = true;
    await click(root, "#save");
    expect(vi.mocked(ipc.saveSettings).mock.calls[1].slice(1)).toEqual([null, true]);
    expect(status(root)).toBe("Saved");
    expect(state.hasKey).toBe(false);
    expect(removeControlShown(root)).toBe(false);
    expect(input(root, "#clear_key").checked).toBe(false);
    expect(input(root, "#api_key").placeholder).not.toBe("saved");
  });

  it("first key save, then remove, without reopening the window", async () => {
    const root = await mount({ has_key: false });
    const state = fakeBackend(false);
    expect(removeControlShown(root)).toBe(false);
    input(root, "#api_key").value = "sk-first";
    await click(root, "#save");
    expect(state.hasKey).toBe(true);
    expect(removeControlShown(root)).toBe(true);
    expect(input(root, "#api_key").value).toBe("");
    expect(input(root, "#api_key").placeholder).toBe("saved");

    input(root, "#clear_key").checked = true;
    await click(root, "#save");
    expect(vi.mocked(ipc.saveSettings).mock.calls[1].slice(1)).toEqual([null, true]);
    expect(state.hasKey).toBe(false);
    expect(removeControlShown(root)).toBe(false);
  });

  it("keeps the typed key when the save fails", async () => {
    const root = await mount();
    vi.mocked(ipc.saveSettings).mockRejectedValue({ kind: "Other", message: "choose one or two languages" });
    input(root, "#api_key").value = "sk-typed";
    await click(root, "#save");
    expect(input(root, "#api_key").value).toBe("sk-typed");
  });

  it("shows 'Connected' when the test succeeds, with the form values and no typed key", async () => {
    vi.mocked(ipc.testConnection).mockResolvedValue(undefined);
    const root = await mount();
    await click(root, "#test");
    expect(root.querySelector("#status")!.textContent).toBe("Connected");
    expect(vi.mocked(ipc.testConnection).mock.calls[0][0].base_url).toBe("http://localhost:8317/v1");
    expect(vi.mocked(ipc.testConnection).mock.calls[0][1]).toBeNull();
  });

  it("shows the error message when the test fails", async () => {
    vi.mocked(ipc.testConnection).mockRejectedValue({ kind: "Unreachable", message: "Cannot reach http://x/v1" });
    const root = await mount();
    await click(root, "#test");
    expect(root.querySelector("#status")!.textContent).toBe("Cannot reach http://x/v1");
  });

  it("warns when the keyring cannot store the key", async () => {
    vi.mocked(ipc.saveSettings).mockRejectedValue({ kind: "Keyring", message: "no secret service" });
    const root = await mount();
    await click(root, "#save");
    expect(root.querySelector("#status")!.textContent).toBe(
      "The key cannot be saved on this system; it is kept until you quit.",
    );
  });

  it("shows another save error as its message", async () => {
    vi.mocked(ipc.saveSettings).mockRejectedValue({ kind: "Other", message: "choose one or two languages" });
    const root = await mount();
    await click(root, "#save");
    expect(root.querySelector("#status")!.textContent).toBe("choose one or two languages");
  });

  it("groups the fields under four labelled sections, in order", async () => {
    const root = await mount();
    const sections = [...root.querySelectorAll("section")];
    expect(sections.map((s) => s.querySelector(".label")!.textContent)).toEqual([
      "Connection",
      "Explanations",
      "Shortcut",
      "History",
    ]);
    expect(sections[0].querySelector("#base_url, #model, #api_key")).toBeTruthy();
    expect(sections[1].querySelector("input[name=language]")).toBeTruthy();
    expect(sections[2].querySelector("#hotkey")).toBeTruthy();
    expect(sections[3].querySelector("#save_history")).toBeTruthy();
  });

  it("styles Save as the one primary button and Test connection as quiet", async () => {
    const root = await mount();
    expect(root.querySelector("#save")!.className).toContain("primary");
    expect(root.querySelector("#test")!.className).toContain("btn");
    expect(root.querySelector("#test")!.className).not.toContain("primary");
  });

  it("marks #status as an error after a failed save or test, and clears it on success", async () => {
    const root = await mount();
    const st = root.querySelector("#status")!;
    vi.mocked(ipc.saveSettings).mockRejectedValue({ kind: "Other", message: "nope" });
    await click(root, "#save");
    expect(st.classList.contains("error")).toBe(true);

    vi.mocked(ipc.saveSettings).mockResolvedValue(undefined);
    vi.mocked(ipc.getSettings).mockResolvedValue(view);
    await click(root, "#save");
    expect(st.classList.contains("error")).toBe(false);

    vi.mocked(ipc.testConnection).mockRejectedValue({ kind: "Unreachable", message: "Cannot reach" });
    await click(root, "#test");
    expect(st.classList.contains("error")).toBe(true);

    vi.mocked(ipc.testConnection).mockResolvedValue(undefined);
    await click(root, "#test");
    expect(st.classList.contains("error")).toBe(false);
  });

  it("shows the note only when the notConfigured flag is in the URL", async () => {
    const flagged = await mount({}, "?notConfigured=1");
    expect(flagged.querySelector("#note")!.textContent).toBe("Set the AI endpoint to start checking.");
    const plain = await mount();
    expect(plain.querySelector("#note")).toBeNull();
  });
});
