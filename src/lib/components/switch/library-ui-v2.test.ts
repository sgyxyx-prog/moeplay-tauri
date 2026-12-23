import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";
import type { Game } from "../../stores/games.svelte";

vi.mock("./useGamepad.svelte", () => ({ attachGamepad: () => Object.assign(() => {}, {}) }));
vi.mock("gsap", () => ({ gsap: { context: () => ({ revert: () => {} }), from: () => {} } }));

import TileCard from "./TileCard.svelte";
import TileRail from "./TileRail.svelte";

const games = [
  { id: "game-a", name: "星海回声", favorite: false, tags: [], metadata: {}, play_tracker: {}, save_data: {}, screenshots: [] },
  { id: "game-b", name: "夏日列车", favorite: true, tags: [], metadata: {}, play_tracker: {}, save_data: {}, screenshots: [] },
] as unknown as Game[];

describe("library UI-v2 migration contract", () => {
  it("keeps every scoped production component on the frozen UI-v2 surface", () => {
    const files = {
      SwitchHome: readFileSync(resolve("src/lib/components/switch/SwitchHome.svelte"), "utf8"),
      GameGrid: readFileSync(resolve("src/lib/components/GameGrid.svelte"), "utf8"),
      GameCard: readFileSync(resolve("src/lib/components/GameCard.svelte"), "utf8"),
      GameDetail: readFileSync(resolve("src/lib/components/GameDetailPage.svelte"), "utf8"),
      TileCard: readFileSync(resolve("src/lib/components/switch/TileCard.svelte"), "utf8"),
    };

    expect(files.SwitchHome).toContain('<PageShell as="div"');
    expect(files.SwitchHome).toContain("<PageHeader");
    expect(files.SwitchHome).toContain("<FilterBar");
    expect(files.SwitchHome).toContain("<AsyncState");
    expect(files.GameGrid).toContain("<ContentGrid");
    expect(files.GameGrid).toContain("data-route-scroll");
    expect(files.GameCard).toContain("<MediaCard");
    expect(files.TileCard).toContain("<MediaCard");
    expect(files.GameDetail).toContain("<DetailPanel");
    expect(files.GameDetail).toContain('class="hero-contact-sheet"');
    expect(files.GameDetail).toContain("width: 100vw");
    expect(files.GameCard).not.toContain("window.confirm");
  });

  it("gives tile cards stable roving focus and separate states", async () => {
    const pick = vi.fn();
    const launch = vi.fn();
    const view = render(TileCard, {
      props: {
        game: games[0],
        selected: true,
        disabled: false,
        loading: false,
        focusKey: "game-card-game-a",
        tabIndex: 0,
        onpick: pick,
        onlaunch: launch,
      },
    });

    const button = screen.getByRole("button", { name: "打开 星海回声" });
    await waitFor(() => {
      expect(button).toHaveAttribute("data-focus-key", "game-card-game-a");
      expect(button).toHaveAttribute("tabindex", "0");
    });
    expect(view.container.querySelector("[data-selected='true']")).toBeInTheDocument();

    await fireEvent.keyDown(button, { key: "Enter" });
    expect(pick).toHaveBeenCalledOnce();
    await fireEvent.keyDown(button, { key: " " });
    expect(launch).toHaveBeenCalledOnce();
  });

  it("moves real DOM focus through the recent rail", async () => {
    const onselect = vi.fn();
    const onactivate = vi.fn();
    render(TileRail, {
      props: {
        items: games,
        selectedId: "game-a",
        onselect,
        onactivate,
        onlaunch: vi.fn(),
        onshowall: vi.fn(),
      },
    });

    const first = screen.getByRole("button", { name: "打开 星海回声" });
    const second = screen.getByRole("button", { name: "打开 夏日列车" });
    first.focus();
    await fireEvent.keyDown(first, { key: "ArrowRight" });
    await waitFor(() => expect(second).toHaveFocus());
    expect(onselect).toHaveBeenLastCalledWith("game-b");

    await fireEvent.keyDown(second, { key: "Enter" });
    expect(onactivate).toHaveBeenCalledWith("game-b");
  });

  it("uses an editorial full-bleed cinema stage and borderless browse chrome", () => {
    const nav = readFileSync(resolve("src/lib/shell/GlobalTopNavigation.svelte"), "utf8");
    const shell = readFileSync(resolve("src/lib/features/media-workspace/shell/MediaWorkspaceShell.svelte"), "utf8");
    const switcher = readFileSync(resolve("src/lib/features/media-workspace/components/MediaModeSwitcher.svelte"), "utf8");
    const visualSvelte = readFileSync(resolve("src/lib/features/media-workspace/v2/GameVisualV2.svelte"), "utf8");
    const sceneSvelte = readFileSync(resolve("src/lib/features/media-workspace/v2/GameSceneV2.svelte"), "utf8");
    const visualCss = readFileSync(resolve("src/lib/features/media-workspace/styles/game-visual.css"), "utf8");
    const sceneCss = readFileSync(resolve("src/lib/features/media-workspace/styles/game-scene.css"), "utf8");
    const workspaceCss = readFileSync(resolve("src/lib/features/media-workspace/styles/media-workspace.css"), "utf8");

    // Calm borderless top navigation bar (no glass capsule, no neon/hardcoded colors)
    expect(nav).toContain("height: 60px;");
    expect(nav).toContain("border: 0;");
    expect(nav).toContain("box-shadow: none;");
    expect(nav).not.toContain("#c7472f");
    expect(nav).not.toContain("#050505");

    // Redundant chrome, English uppercase monospace labels, and fake 01/02/03 numbering are removed
    expect(visualSvelte).not.toContain('class="nd-register"');
    expect(visualSvelte).not.toContain('class="nd-cover-window"');
    expect(visualSvelte).not.toContain("MOEPLAY / GAME CUBE");
    expect(visualSvelte).not.toContain("PLAYTIME");
    expect(visualSvelte).not.toContain("LIBRARY");
    expect(visualSvelte).not.toContain("nd-chroma-glow");
    expect(sceneSvelte).not.toContain('class="fs-header"');
    expect(sceneSvelte).not.toContain("CURRENT FRAME");
    expect(sceneSvelte).not.toContain("fs-frame-number");
    expect(switcher).not.toContain("mw-mode-switcher__number");
    expect(switcher).not.toContain("mw-mode-switcher__rail");
    expect(shell).toContain("mw-shell--browse");
    expect(shell).toContain("compact label=");
    expect(shell).not.toContain("电影档案");

    // Editorial flat buttons, serif headlines, and quiet hairline directory
    expect(visualCss).toContain("Shippori Mincho");
    expect(visualCss).toContain("border-radius: 2px");
    expect(visualCss).toContain("width: 1px;");
    expect(visualCss).toContain("#F0EDE6");
    expect(visualCss).toContain("#1A1816");
    expect(sceneCss).toContain("Shippori Mincho");
    expect(sceneCss).toContain("border-radius: 2px");
    expect(workspaceCss).toContain("border-radius: 0;");
    expect(workspaceCss).toContain("mw-mode-switcher button.active::after");
  });
});


