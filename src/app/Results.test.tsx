import { afterEach, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  render,
  screen,
  fireEvent,
  waitFor,
} from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import type { Page } from "../services";
import { VisualThumbnail } from "./VisualThumbnail";
import { Results } from "./Results";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.resetAllMocks();
  localStorage.clear();
});
const settings = {
  text: "",
  category: "",
  searchFor: vi.fn(),
  suggest: vi.fn(),
  similar: vi.fn(),
  revision: "one",
};
const page: Page = {
  terms: ["apple"],
  more: false,
  ms: 1,
  rows: Array.from({ length: 60 }, (_, i) => ({
    id: i,
    name: "file " + i,
    path: "/fixture/file " + i,
    parent: "/fixture",
    status: "Indexed",
    category: "document",
    size: 1200,
    created: null,
    modified: 1,
    snippet: null,
  })),
};

it("keeps scroll updates local to virtual rows, resets on new searches and preserves selection", async () => {
  const text = "apple\n" + "content\n".repeat(198) + "apple";
  const read = vi.fn(() => text);
  const doc = {
    kind: "document",
    format: "txt",
    part: 1,
    parts: 1,
    sections: [
      {
        line: 1,
        label: "",
        get text() {
          return read();
        },
      },
    ],
  };
  vi.mocked(invoke).mockImplementation(async (name) =>
    name === "search" ? page : doc,
  );
  const el = render(<Results {...settings} />);
  await screen.findByLabelText("Next match");
  const code = document.querySelector(".passages code")!;
  const list = screen.getByRole("listbox");
  const start = read.mock.calls.length;
  for (let i = 0; i < 96; i++) {
    list.scrollTop = Math.abs(48 - i) * 76;
    fireEvent.scroll(list);
    expect(list.querySelectorAll("[role=option]").length).toBeLessThanOrEqual(
      24,
    );
  }
  expect(code.textContent).toBe(text + "\n");
  expect(read.mock.calls.length).toBe(start);
  expect(code.querySelectorAll("span")).toHaveLength(0);
  expect(code.querySelectorAll("mark")).toHaveLength(2);
  expect(list.hasAttribute("aria-activedescendant")).toBe(false);
  fireEvent.click(list.querySelector("#file45")!);
  expect(list.getAttribute("aria-activedescendant")).toBe("file45");
  expect(document.querySelector(".inspector h3")?.textContent).toBe("file 45");
  el.rerender(<Results {...settings} revision="two" />);
  await waitFor(() =>
    expect(
      vi.mocked(invoke).mock.calls.filter(([n]) => n === "search"),
    ).toHaveLength(2),
  );
  expect(list.getAttribute("aria-activedescendant")).toBe("file45");
  expect(list.scrollTop).toBe(47 * 76);
  el.rerender(<Results {...settings} revision="two" text="apple" />);
  await waitFor(() =>
    expect(list.getAttribute("aria-activedescendant")).toBe("file0"),
  );
  expect(list.scrollTop).toBe(0);
});

function canvasHarness() {
  vi.stubGlobal(
    "ImageData",
    class {
      constructor(
        public data: Uint8ClampedArray,
        public width: number,
        public height: number,
      ) {}
    },
  );
  const draw = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    putImageData: draw,
  } as unknown as CanvasRenderingContext2D);
  return draw;
}

it("releases detached image canvases across zoom, hide and restore", async () => {
  const draw = canvasHarness();
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "search") return page;
    if (name === "load_preview")
      return new Uint32Array([2, 1, 2, 1, 0xffaa1111, 0]).buffer;
  });
  const el = render(<Results {...settings} />);
  const read = () =>
    screen.findByLabelText<HTMLCanvasElement>("Static image preview");
  const first = await read();
  expect(first.width).toBe(2);
  fireEvent.click(screen.getByLabelText("Zoom in"));
  const zoomed = await read();
  expect(first.width).toBe(0);
  expect(draw).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByLabelText("Zoom out"));
  expect(draw).toHaveBeenCalledTimes(2);
  el.rerender(<Results {...settings} hidden />);
  expect(zoomed.width).toBe(0);
  el.rerender(<Results {...settings} />);
  const restored = await read();
  expect(restored.height).toBe(1);
  expect(draw).toHaveBeenCalledTimes(3);
  fireEvent.click(screen.getByLabelText("Hide preview"));
  expect(restored.height).toBe(0);
});

it("does not enqueue a second thumbnail when a row returns during decoding", async () => {
  const draw = canvasHarness();
  let see!: (visible: boolean) => void;
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      constructor(cb: (entries: { isIntersecting: boolean }[]) => void) {
        see = (visible) => cb([{ isIntersecting: visible }]);
      }
      observe() {}
      disconnect() {}
    },
  );
  vi.mocked(invoke).mockResolvedValue(
    new Uint32Array([2, 1, 2, 1, 0xffaa1111, 0]).buffer,
  );
  const { container, unmount } = render(
    <VisualThumbnail id={10} job={8} request={2} />,
  );
  const tile = container.querySelector("canvas")!;
  await act(async () => {
    see(true);
    see(false);
    see(true);
  });
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(draw).toHaveBeenCalledTimes(1);
  expect(tile.width).toBe(2);
  unmount();
  expect(tile.width).toBe(0);
});
