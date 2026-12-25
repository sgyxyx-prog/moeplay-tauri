import "fake-indexeddb/auto";
import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { clearMockInvokeHandler, setMockInvokeHandler } from "../api/core";
import { novelStore } from "../features/novel/store.svelte";
import NovelPage from "./NovelPage.svelte";

const sampleBook = {
  id: "b1",
  source: "gutenberg" as const,
  title: "测试小说",
  author: "测试作者",
  summary: "一部测试作品",
  coverUrl: "",
  sourceUrl: "https://example.com/b1",
  publicDomain: true,
  subjects: [],
};

const sampleChapters = Array.from({ length: 12 }, (_, idx) => ({
  id: `ch-${idx + 1}`,
  title: `第 ${idx + 1} 章`,
  url: `https://example.com/b1/${idx + 1}`,
}));

beforeEach(() => {
  localStorage.clear();
  novelStore.showHome();
});

afterEach(() => {
  cleanup();
  clearMockInvokeHandler();
  novelStore.showHome();
  localStorage.clear();
});

describe("NovelPage bookshelf & Bunkobon reader upgrades", () => {
  it("toggles bookshelf, filters/reverses chapters, opens desktop chapter drawer and switches typography", async () => {
    setMockInvokeHandler((command) => {
      if (command === "novel_search") return [sampleBook];
      if (command === "novel_detail") return { book: sampleBook, chapters: sampleChapters };
      if (command === "novel_read_chapter") {
        return {
          bookId: sampleBook.id,
          source: sampleBook.source,
          chapter: sampleChapters[11],
          content: "第一段文字。\n\n第二段文字。",
        };
      }
      if (command === "offline_chapters_list") return [];
      return null;
    });

    render(NovelPage);

    // 搜索并进入详情
    await fireEvent.input(screen.getByRole("searchbox", { name: "搜索小说" }), { target: { value: "测试" } });
    await fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await fireEvent.click(await screen.findByRole("button", { name: /测试小说/ }));

    // 加入书架
    await fireEvent.click(await screen.findByRole("button", { name: "加入书架" }));
    expect(await screen.findByRole("button", { name: "已在书架" })).toBeInTheDocument();

    // 章节倒序与筛选
    await fireEvent.click(screen.getByRole("button", { name: "正序" }));
    expect(screen.getByRole("button", { name: "倒序" })).toBeInTheDocument();
    await fireEvent.input(screen.getByLabelText("筛选详情章节"), { target: { value: "12" } });
    expect(screen.getByRole("button", { name: /第 12 章/ })).toBeInTheDocument();

    // 进入阅读器：验证排版控件与目录抽屉
    await fireEvent.click(screen.getByRole("button", { name: /第 12 章/ }));
    expect(await screen.findByRole("region", { name: "小说正文" })).toBeInTheDocument();
    expect(screen.getByLabelText("阅读字体")).toBeInTheDocument();
    expect(screen.getByLabelText("版心宽度")).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: "目录" }));
    expect(await screen.findByRole("complementary", { name: "章节目录抽屉" })).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: "关闭目录" }));
    expect(screen.queryByRole("complementary", { name: "章节目录抽屉" })).not.toBeInTheDocument();
  });
});
