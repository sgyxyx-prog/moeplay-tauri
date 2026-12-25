import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { clearMockInvokeHandler, setMockInvokeHandler } from "../../api/core";
import { animeStore, type AnimeRule } from "../../stores/anime.svelte";
import SourceSheet from "./SourceSheet.svelte";

function makeRule(name: string): AnimeRule {
  return {
    name,
    version: "1.0.0",
    baseUrl: `https://${name}.example.com`,
    searchURL: `https://${name}.example.com/s?q=@keyword`,
    searchList: "",
    searchName: "",
    searchResult: "",
    chapterRoads: "",
    chapterResult: "",
    muliSources: false,
    useWebview: false,
    useNativePlayer: true,
    usePost: false,
    useLegacyParser: false,
    adBlocker: false,
    userAgent: "",
    referer: "",
    api: "",
    type: "",
  };
}

afterEach(() => {
  cleanup();
  clearMockInvokeHandler();
  animeStore.sourceSheetOpen = false;
  localStorage.clear();
});

describe("SourceSheet upgraded workflow", () => {
  it("classifies unsupported/captcha/error, filters hits only, supports alias re-search, and reverses/filters episodes", async () => {
    const calls: Array<{ ruleName: string; keyword: string }> = [];
    setMockInvokeHandler((command, args = {}) => {
      if (command === "anime_set_rules" || command === "anime_add_rule" || command === "anime_remove_rule") return null;
      if (command === "anime_search") {
        const ruleName = String(args.ruleName ?? "");
        const keyword = String(args.keyword ?? "");
        calls.push({ ruleName, keyword });
        if (ruleName === "src-ok") return [{ name: "测试番剧 第二季", url: "https://ok/1" }];
        if (ruleName === "src-unsup") throw new Error("UNSUPPORTED_SEARCH: 该规则未配置搜索地址");
        if (ruleName === "src-cap") throw new Error("CAPTCHA_REQUIRED: 需要验证");
        throw new Error("timeout");
      }
      if (command === "anime_fetch_roads") {
        return [{
          name: "主线路",
          episodes: Array.from({ length: 24 }, (_, idx) => ({ name: `第${idx + 1}集`, url: `https://ok/ep-${idx + 1}` })),
        }];
      }
      return null;
    });

    // 注入规则并打开面板
    for (const name of ["src-unsup", "src-cap", "src-err", "src-ok"]) {
      await animeStore.addRule(makeRule(name));
    }
    animeStore.openInfo({
      id: 42,
      name: "Test Anime S2",
      name_cn: "测试番剧 第二季",
      image: "",
      summary: "",
      air_date: "",
      air_weekday: 1,
      eps_count: 12,
      rating: 8.5,
      rank: 10,
    });
    animeStore.openSourceSheet();

    render(SourceSheet);

    // 汇总状态应区分 命中 / 需验证 / 无搜索 / 失败
    expect(await screen.findByText("1 命中")).toBeInTheDocument();
    expect(screen.getByText(/1 需验证/)).toBeInTheDocument();
    expect(screen.getByText(/1 无搜索/)).toBeInTheDocument();
    expect(screen.getByText(/1 失败/)).toBeInTheDocument();

    // 只看命中
    await fireEvent.click(screen.getByRole("button", { name: "只看命中" }));
    expect(screen.getAllByRole("tab")).toHaveLength(1);
    expect(screen.getByRole("tab", { name: /src-ok/ })).toBeInTheDocument();

    // 点击别名芯片重新检索
    await fireEvent.click(screen.getByRole("button", { name: "测试番剧" }));
    expect(calls.some((c) => c.keyword === "测试番剧")).toBe(true);

    // 进入选集 -> 倒序 -> 筛选（别名芯片与搜索结果同名，限定到 .result-item）
    const matches = await screen.findAllByRole("button", { name: "测试番剧 第二季" });
    const resultItem = matches.find((el) => el.classList.contains("result-item"));
    expect(resultItem).toBeDefined();
    await fireEvent.click(resultItem!);
    expect(await screen.findByRole("button", { name: "第1集" })).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: "正序" }));
    expect(screen.getByRole("button", { name: "倒序" })).toBeInTheDocument();
    await fireEvent.input(screen.getByLabelText("筛选剧集"), { target: { value: "24" } });
    expect(screen.getByRole("button", { name: "第24集" })).toBeInTheDocument();
  });
});
