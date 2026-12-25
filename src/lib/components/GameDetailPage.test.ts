import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { clearMockInvokeHandler, setMockInvokeHandler } from "../api/core";
import { gameStore, type Game } from "../stores/games.svelte";
import GameDetailPage from "./GameDetailPage.svelte";

const sampleGame: Game = {
  id: "g-1",
  name: "测试视觉小说",
  exe_path: "C:\\Games\\Test\\game.exe",
  install_dir: "C:\\Games\\Test",
  favorite: false,
  hidden: false,
  tags: ["ADV"],
  tag_entries: [],
  aliases: [],
  screenshots: ["https://example.com/s1.jpg", "https://example.com/s2.jpg"],
  add_date: "2026-01-01T00:00:00Z",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  play_time_seconds: 3600,
  metadata: {
    developer: "TestDev",
    genres: [],
    languages: ["ja"],
    voice_languages: [],
    stores: [],
  },
  play_tracker: {
    completion_status: "playing",
    finished: false,
    total_seconds: 3600,
    sessions: [],
    achievements_total: 10,
    achievements_unlocked: 3,
    completion_count: 0,
  },
  save_data: {
    auto_backup: false,
    backup_interval_minutes: 30,
    max_backups: 5,
    backups: [],
    cloud_sync: false,
  },
};

afterEach(() => {
  cleanup();
  clearMockInvokeHandler();
});

describe("GameDetailPage actions & screenshot lightbox", () => {
  it("toggles favorite, updates completion status, and navigates lightbox with Escape isolation", async () => {
    let statusUpdated: string | null = null;
    let currentGame: Game = { ...sampleGame };
    setMockInvokeHandler((command, args = {}) => {
      if (command === "get_games") return [currentGame];
      if (command === "toggle_favorite") {
        currentGame = { ...currentGame, favorite: !currentGame.favorite };
        return currentGame;
      }
      if (command === "update_completion_status") {
        statusUpdated = String(args.status);
        currentGame = {
          ...currentGame,
          play_tracker: { ...currentGame.play_tracker, completion_status: args.status as Game["play_tracker"]["completion_status"] },
        };
        return currentGame;
      }
      return [];
    });

    await gameStore.load();
    gameStore.selectGame("g-1");

    render(GameDetailPage);

    // 收藏切换
    const favBtn = await screen.findByRole("button", { name: "收藏游戏" });
    await fireEvent.click(favBtn);
    expect(await screen.findByRole("button", { name: "取消收藏" })).toHaveAttribute("aria-pressed", "true");

    // 游玩状态切换
    const statusSelect = screen.getByLabelText("游玩状态");
    await fireEvent.change(statusSelect, { target: { value: "completed" } });
    expect(statusUpdated).toBe("completed");

    // 打开截图灯箱 -> 下一张 -> Escape 只关闭灯箱不退出详情页
    await fireEvent.click(screen.getByRole("button", { name: "放大查看截图 1" }));
    expect(await screen.findByRole("dialog", { name: "游戏截图预览" })).toBeInTheDocument();
    expect(screen.getByText("1 / 2")).toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "下一张截图" }));
    expect(screen.getByText("2 / 2")).toBeInTheDocument();

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "游戏截图预览" })).not.toBeInTheDocument();
    expect(screen.getByTestId("game-detail-page")).toBeInTheDocument();
  });
});
