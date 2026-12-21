import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { appendThumb, resetSelection, setSelected } from "./grid";
import type { ImageEntry, LoadDone } from "./types";

export let currentDir: string | undefined;
export let currentSort = "name";

let unlisteners: UnlistenFn[] = [];
// Tags each load so events from a superseded backend worker are ignored.
let loadSeq = 0;

export function stopListening(): void {
  unlisteners.forEach((fn) => fn());
  unlisteners = [];
}

function refocus(): void {
  invoke("focus_window").then(() => (document.activeElement as HTMLElement | null)?.blur()).catch(console.error);
}

function showStatus(grid: HTMLElement, text: string, isError = false): void {
  const p = document.createElement("p");
  p.className = isError ? "status error" : "status";
  p.textContent = text;
  grid.replaceChildren(p);
}

export async function loadImages(dir?: string, sort = currentSort): Promise<void> {
  const id = ++loadSeq;
  stopListening();
  currentDir = dir;
  currentSort = sort;
  resetSelection();

  const grid = document.getElementById("grid")!;
  const dirLabel = document.getElementById("current-dir")!;

  if (grid.querySelector(".thumb-item")) {
    grid.classList.add("reorder-out");
    await new Promise<void>(r => setTimeout(r, 140));
    grid.classList.remove("reorder-out");
    if (id !== loadSeq) return;
    refocus();
  }

  showStatus(grid, "Loading...");
  let first = true;

  const [unlistenThumb, unlistenDone] = await Promise.all([
    listen<ImageEntry>("thumbnail", (e) => {
      if (e.payload.load_id !== id) return;
      if (first) {
        grid.replaceChildren();
        first = false;
      }
      appendThumb(e.payload, false, currentSort);
    }),
    listen<LoadDone>("load-done", (e) => {
      if (e.payload.load_id !== id) return;
      stopListening();
      if (first) {
        showStatus(grid, "No images found.");
      } else {
        setSelected(0);
        refocus();
      }
      console.log(`[wallpaper] Done — ${e.payload.loaded} loaded, ${e.payload.skipped} skipped`);
    }),
  ]);

  if (id !== loadSeq) {
    unlistenThumb();
    unlistenDone();
    return;
  }
  unlisteners = [unlistenThumb, unlistenDone];

  try {
    const resolved = await invoke<string>("start_load_images", { dir: dir ?? null, sortBy: sort, loadId: id });
    if (id === loadSeq) dirLabel.textContent = resolved;
  } catch (err) {
    if (id !== loadSeq) return;
    stopListening();
    showStatus(grid, `Error: ${err}`, true);
  }
}
