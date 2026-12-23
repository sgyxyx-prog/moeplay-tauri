import { fireEvent, render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Game } from "../../stores/games.svelte";

const mocks = vi.hoisted(() => {
  const games = Array.from({ length: 10_000 }, (_, index) => ({
    id: `game-${index}`,
    name: `Game ${index}`,
    exe_path: `C:\\Games\\Game${index}\\game.exe`,
    created_at: "2026-07-01T08:00:00.000Z",
    updated_at: "2026-07-10T10:00:00.000Z",
    screenshots: [],
    favorite: false,
    hidden: false,
    tags: [],
    metadata: { release_year: 2026 },
    play_tracker: { completion_status: "not_started", user_rating: 0 },
    save_data: {},
    aliases: [],
    tag_entries: [],
    play_time_seconds: 0,
  })) as unknown as Game[];

  return {
    gameStore: {
      games,
      allGames: games,
      loading: false,
      availabilityScope: "all",
      quickFilter: null as string | null,
      filterTag: null as string | null,
      sortBy: "recent",
      searchQuery: "",
      selectionMode: false,
      isSelected: () => false,
      selectGame: vi.fn(),
      toggleSelection: vi.fn(),
      toggleFavorite: vi.fn(async () => undefined),
      deleteGame: vi.fn(async () => undefined),
      importGame: vi.fn(async () => undefined),
    },
    uiStore: {
      viewMode: "grid" as "grid" | "compact" | "list",
      libraryMode: "all",
      notify: vi.fn(),
    },
    routerStore: {
      current: { view: "home", scrollOffset: 0 },
    },
  };
});

vi.mock("../../stores/games.svelte", () => ({
  gameStore: mocks.gameStore,
}));

vi.mock("../../stores/ui.svelte", () => ({
  uiStore: mocks.uiStore,
}));

vi.mock("../../stores/router.svelte", () => ({
  routerStore: mocks.routerStore,
  navigateTo: vi.fn(),
  openOverlay: vi.fn(),
  closeOverlay: vi.fn(),
}));

vi.mock("../../stores/settings.svelte", () => ({
  settingsStore: { settings: { nsfw_display_mode: "show" } },
}));

vi.mock("gsap", () => ({
  gsap: {
    context: (fn: () => void) => {
      fn();
      return { revert: vi.fn() };
    },
    from: vi.fn(),
  },
}));

import GameGrid from "../GameGrid.svelte";

const CONTAINER_WIDTH = 1200;
const VIEWPORT_HEIGHT = 720;
const PADDING_X = 28;
const PADDING_TOP = 24;
const PADDING_BOTTOM = 32;

function expectedGeometry(itemCount: number, mode: "grid" | "compact" | "list") {
  const isList = mode === "list";
  const isCompact = mode === "compact";
  const gap = isCompact ? 12 : 16;
  const minColumnWidth = isCompact ? 132 : 150;
  const cardChrome = isCompact ? 58 : 48;
  const columnCount = isList
    ? 1
    : Math.max(1, Math.floor((CONTAINER_WIDTH - PADDING_X * 2 + gap) / (minColumnWidth + gap)));
  const columnWidth = isList
    ? CONTAINER_WIDTH - PADDING_X * 2
    : Math.max(minColumnWidth, (CONTAINER_WIDTH - PADDING_X * 2 - gap * (columnCount - 1)) / columnCount);
  const rowHeight = isList ? 96 : Math.round(columnWidth * 1.5 + cardChrome);
  const rowCount = Math.ceil(itemCount / columnCount);
  const totalHeight = PADDING_TOP + PADDING_BOTTOM + rowCount * rowHeight + Math.max(0, rowCount - 1) * gap;
  return { gap, cardChrome, columnCount, columnWidth, rowHeight, rowCount, totalHeight };
}

class MockResizeObserver {
  private readonly cb: ResizeObserverCallback;
  observed: Element[] = [];
  static instances: MockResizeObserver[] = [];

  constructor(cb: ResizeObserverCallback) {
    this.cb = cb;
    MockResizeObserver.instances.push(this);
  }

  observe = vi.fn((el: Element) => {
    this.observed.push(el);
  });
  unobserve = vi.fn();
  disconnect = vi.fn();

  trigger(width: number, height: number) {
    this.cb([{ contentRect: { width, height } } as ResizeObserverEntry], this as unknown as ResizeObserver);
  }
}

beforeEach(() => {
  MockResizeObserver.instances = [];
  mocks.uiStore.viewMode = "grid";
  vi.stubGlobal("ResizeObserver", MockResizeObserver);
  Object.defineProperty(window, "innerWidth", { configurable: true, value: CONTAINER_WIDTH + 96 });
  Object.defineProperty(window, "innerHeight", { configurable: true, value: VIEWPORT_HEIGHT + 120 });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    if (this.dataset.testid === "game-library-scroll") {
      return {
        x: 0,
        y: 0,
        top: 0,
        left: 0,
        right: CONTAINER_WIDTH,
        bottom: VIEWPORT_HEIGHT,
        width: CONTAINER_WIDTH,
        height: VIEWPORT_HEIGHT,
        toJSON: () => ({}),
      } as DOMRect;
    }
    return {
      x: 0,
      y: 0,
      top: 0,
      left: 0,
      right: 0,
      bottom: 0,
      width: 0,
      height: 0,
      toJSON: () => ({}),
    } as DOMRect;
  });
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("GameGrid 2:3 virtual scroll geometry (10,000 items)", () => {
  it("computes exact 2:3 poster rowHeight and totalHeight in normal grid mode and renders < 80 cards", async () => {
    const { container } = render(GameGrid);
    const canvas = container.querySelector<HTMLElement>(".virtual-canvas")!;
    const scroller = container.querySelector<HTMLElement>("[data-testid='game-library-scroll']")!;
    const expected = expectedGeometry(10_000, "grid");

    expect(canvas.style.height).toBe(`${expected.totalHeight}px`);
    expect(canvas.style.getPropertyValue("--grid-cols")).toBe(String(expected.columnCount));
    const initialCards = container.querySelectorAll("[data-testid^='game-card-']");
    expect(initialCards.length).toBeGreaterThan(0);
    expect(initialCards.length).toBeLessThan(80);
    expect(container.querySelector("[data-testid='game-card-game-0']")).not.toBeNull();

    scroller.scrollTop = expected.totalHeight - VIEWPORT_HEIGHT;
    await fireEvent.scroll(scroller);

    await waitFor(() => {
      expect(container.querySelector("[data-testid='game-card-game-9999']")).not.toBeNull();
    });
    const bottomCards = container.querySelectorAll("[data-testid^='game-card-']");
    expect(bottomCards.length).toBeLessThan(80);
  });

  it("uses compact 2:3 poster chrome (58px) and keeps bottom row visible with < 80 mounted cards", async () => {
    mocks.uiStore.viewMode = "compact";
    const { container } = render(GameGrid);
    const canvas = container.querySelector<HTMLElement>(".virtual-canvas")!;
    const scroller = container.querySelector<HTMLElement>("[data-testid='game-library-scroll']")!;
    const expected = expectedGeometry(10_000, "compact");

    expect(canvas.style.height).toBe(`${expected.totalHeight}px`);
    expect(container.querySelectorAll("[data-testid^='game-card-']").length).toBeLessThan(80);

    scroller.scrollTop = expected.totalHeight - VIEWPORT_HEIGHT;
    await fireEvent.scroll(scroller);

    await waitFor(() => {
      expect(container.querySelector("[data-testid='game-card-game-9999']")).not.toBeNull();
    });
    expect(container.querySelectorAll("[data-testid^='game-card-']").length).toBeLessThan(80);
  });

  it("refines cardChrome via ResizeObserver on the first rendered card", async () => {
    const { container } = render(GameGrid);
    const canvas = container.querySelector<HTMLElement>(".virtual-canvas")!;
    const expected = expectedGeometry(10_000, "grid");
    expect(canvas.style.height).toBe(`${expected.totalHeight}px`);

    const cardWidth = 180;
    const scaledChrome = 64;
    const cardObserver = MockResizeObserver.instances.find((observer) =>
      observer.observed.some((el) => el.getAttribute("data-testid")?.startsWith("game-card-")),
    );
    expect(cardObserver).toBeDefined();
    cardObserver!.trigger(cardWidth, cardWidth * 1.5 + scaledChrome);

    const refinedRowHeight = Math.round(expected.columnWidth * 1.5 + scaledChrome);
    const refinedTotalHeight =
      PADDING_TOP + PADDING_BOTTOM + expected.rowCount * refinedRowHeight + (expected.rowCount - 1) * expected.gap;
    await waitFor(() => {
      expect(canvas.style.height).toBe(`${refinedTotalHeight}px`);
    });
  });

  it("keeps list mode at rowHeight 96 with a single column", () => {
    mocks.uiStore.viewMode = "list";
    const { container } = render(GameGrid);
    const canvas = container.querySelector<HTMLElement>(".virtual-canvas")!;
    const expected = expectedGeometry(10_000, "list");

    expect(canvas.style.height).toBe(`${expected.totalHeight}px`);
    expect(canvas.style.getPropertyValue("--grid-cols")).toBe("1");
    expect(container.querySelectorAll("[data-testid^='game-card-']").length).toBeLessThan(80);
  });
});
