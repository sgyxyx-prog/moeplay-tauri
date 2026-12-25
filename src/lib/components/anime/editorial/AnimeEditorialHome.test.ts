import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import AnimeEditorialHome from "./AnimeEditorialHome.svelte";

afterEach(() => {
  cleanup();
});

describe("AnimeEditorialHome", () => {
  it("supports hero slide switching, continue-watching rail, today count, and ranking index", async () => {
    const onResumeHistory = vi.fn();
    const onOpenSubject = vi.fn();
    const todayWeekday = new Date().getDay() || 7;

    const history = [
      {
        key: "h1",
        name: "最近番剧A",
        ruleName: "AGE",
        sourceUrl: "https://a",
        image: "",
        lastRoad: 0,
        lastEpisode: 2,
        lastEpisodeName: "第 3 话",
        progressMs: 1200,
        updatedAt: new Date().toISOString(),
      },
      {
        key: "h2",
        name: "最近番剧B",
        ruleName: "MXdm",
        sourceUrl: "https://b",
        image: "",
        lastRoad: 0,
        lastEpisode: 0,
        lastEpisodeName: "第 1 话",
        progressMs: 300,
        updatedAt: new Date().toISOString(),
      },
    ];

    const seasonal = [
      { id: 1, name: "Show One", name_cn: "新番甲", image: "", summary: "简介甲", air_date: "2026-10-01", air_weekday: todayWeekday, eps_count: 12, rating: 8.6, rank: 12 },
      { id: 2, name: "Show Two", name_cn: "新番乙", image: "", summary: "简介乙", air_date: "2026-10-02", air_weekday: todayWeekday, eps_count: 24, rating: 9.1, rank: 5 },
    ];

    const schedule = [
      { weekday: todayWeekday, weekday_cn: "今日", items: [seasonal[0]] },
    ];

    render(AnimeEditorialHome, {
      props: {
        history,
        seasonal,
        trending: seasonal,
        topRated: seasonal,
        schedule,
        getImage: (u: string) => u,
        onOpenSubject,
        onResumeHistory,
      },
    });

    // 多图焦点切换
    await fireEvent.click(screen.getByRole("button", { name: /切换到第 2 张精选：新番甲/ }));
    expect(screen.getByRole("heading", { level: 1, name: "新番甲" })).toBeInTheDocument();

    // 继续观看 rail 点击
    await fireEvent.click(screen.getByRole("button", { name: /最近番剧B/ }));
    expect(onResumeHistory).toHaveBeenCalledTimes(1);

    // 今日放送计数 pill
    expect(screen.getByText(/· 1 部/)).toBeInTheDocument();

    // 热度排行榜点击
    await fireEvent.click(screen.getByRole("button", { name: /02.*新番乙/ }));
    expect(onOpenSubject).toHaveBeenCalledTimes(1);
  });
});
