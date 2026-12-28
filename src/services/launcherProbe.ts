import { invoke } from "@tauri-apps/api/core";
const sleep = (n: number) => new Promise((resolve) => setTimeout(resolve, n));
const signal = (label: string) => invoke("frame", { label });
const paint = () =>
  new Promise((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(resolve)),
  );
export async function exercise(field: HTMLInputElement, session: number) {
  if (field.value || document.querySelector("[role=option]"))
    throw Error("Sensitive state retained");
  if (document.activeElement !== field) throw Error("Input focus");
  await paint();
  if (
    document.visibilityState !== "visible" ||
    document.activeElement !== field
  )
    throw Error("Launcher not visible");
  await signal("panelVisible");
  const [focused, physical] = await invoke<[boolean, boolean]>("probe_focus");
  if (physical) {
    await signal("letter");
    for (let i = 0; i < 100 && !field.value; i++) await sleep(8);
    if (field.value !== "r") {
      await signal("missedLetter");
      throw Error("Native input failed");
    }
  }
  await signal("inputReady");
  await signal(focused ? "nativeFocus" : "noFocus");
  if (session <= 3)
    document.documentElement.classList.toggle("dark", session === 3);
  await signal("typing");
  field.value = "report ext:pdf,txt,md,pptx,xlsx";
  field.dispatchEvent(new Event("input"));
  const result = () => document.querySelectorAll("[role=option]");
  for (let n = 0; n < 150 && result().length < 3; n++) await sleep(20);
  if (result().length < 3) throw Error("Missing results");
  await paint();
  await signal("panelResults");
  field.dispatchEvent(
    new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }),
  );
  if (result()[1].getAttribute("aria-selected") !== "true")
    throw Error("Navigation");
  if (session <= 3) {
    await paint();
    await signal(session === 1 ? "launcher-light" : "launcher-dark");
    await sleep(450);
  }
  await sleep(240);
  if (session === 11)
    document.querySelector<HTMLButtonElement>("#all")!.click();
  else
    field.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
}
