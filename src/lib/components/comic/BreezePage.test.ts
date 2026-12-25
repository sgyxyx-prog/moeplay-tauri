import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { clearMockInvokeHandler, setMockInvokeHandler } from "../../api/core";
import BreezePage from "./BreezePage.svelte";

class ImmediateIntersectionObserver {
  private readonly callback: IntersectionObserverCallback;
  root = null;
  rootMargin = "";
  thresholds = [];
  constructor(callback: IntersectionObserverCallback) {
    this.callback = callback;
  }
  observe(target: Element) {
    this.callback([{ isIntersecting: true, target } as IntersectionObserverEntry], this as unknown as IntersectionObserver);
  }
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

afterEach(() => {
  cleanup();
  clearMockInvokeHandler();
  vi.unstubAllGlobals();
});

describe("BreezePage end-user flow", () => {
  it("searches, opens details, reads a chapter, and closes the reader", async () => {
    vi.stubGlobal("IntersectionObserver", ImmediateIntersectionObserver);
    const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
    setMockInvokeHandler((command, args = {}) => {
      calls.push({ cmd: command, args });
      if (command === "breeze_installed") {
        return [{ uuid: "md", name: "MangaDex", version: "1.3.1", installed: true, hasScript: true }];
      }
      if (command === "breeze_catalog") {
        return [{
          repo: "https://github.com/example/mangadex",
          manifest: { uuid: "md", name: "MangaDex", version: "1.3.1", describe: "英文漫画源", creator: "Breeze" },
        }];
      }
      if (command === "breeze_search") {
        return {
          data: {
            items: [{
              id: "kaguya",
              title: "辉夜大小姐想让我告白",
              cover: { url: "https://example.com/kaguya.jpg" },
              extern: { slug: "kaguya" },
            }],
            paging: { page: 1, pages: 1, total: 1, hasReachedMax: true },
          },
        };
      }
      if (command === "breeze_detail") {
        return {
          data: {
            normal: {
              comicInfo: {
                id: "kaguya",
                title: "辉夜大小姐想让我告白",
                creator: { name: "赤坂明" },
                description: "学生会长的恋爱头脑战。",
                cover: { url: "https://example.com/kaguya.jpg" },
                extern: { slug: "kaguya" },
              },
              eps: [{
                requestId: "chapter-1",
                name: "卷 1 第 1 话",
                order: 1,
                extern: { chapter: "1", pages: 1 },
              }],
            },
          },
        };
      }
      if (command === "breeze_read") {
        return {
          data: {
            comic: { title: "辉夜大小姐想让我告白" },
            chapter: {
              pages: [{
                id: "page-1",
                name: "第一页",
                url: "https://example.com/pages/1.png",
                extern: { index: 1 },
              }],
            },
          },
        };
      }
      if (command === "breeze_image") return "iVBORw0KGgoAAAANSUhEUg";
      if (command === "history_list") return [];
      if (command === "history_upsert") return args.item;
      throw new Error(`unexpected command: ${command}`);
    });

    const onclose = vi.fn();
    render(BreezePage, { props: { onclose } });

    expect(await screen.findByRole("heading", { name: "漫画插件源" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /MangaDex/ })).toBeInTheDocument();

    await fireEvent.input(screen.getByLabelText("搜索漫画"), { target: { value: "辉夜" } });
    await fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await fireEvent.click(await screen.findByRole("button", { name: "查看《辉夜大小姐想让我告白》的详情" }));

    expect(await screen.findByRole("heading", { name: "辉夜大小姐想让我告白" })).toBeInTheDocument();
    expect(screen.getByText("作者 · 赤坂明")).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: /卷 1 第 1 话/ }));

    expect(await screen.findByRole("dialog", { name: "辉夜大小姐想让我告白 · 卷 1 第 1 话" })).toBeInTheDocument();
    expect(await screen.findByAltText("第 1 页")).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: "返回详情" }));
    expect(screen.queryByRole("dialog", { name: /辉夜大小姐想让我告白/ })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "辉夜大小姐想让我告白" })).toBeInTheDocument();

    expect(calls.find((call) => call.cmd === "breeze_search")?.args).toEqual({
      uuid: "md",
      keyword: "辉夜",
      page: 1,
      externData: {},
    });
    expect(calls.find((call) => call.cmd === "breeze_read")?.args).toEqual({
      uuid: "md",
      comicId: "kaguya",
      chapterId: "chapter-1",
      externData: { chapter: "1", pages: 1 },
    });
    expect(calls.find((call) => call.cmd === "history_upsert")?.args?.item).toMatchObject({
      contentType: "manga",
      sourceId: "breeze:md",
      contentId: "breeze:md:kaguya",
      chapterId: "chapter-1",
    });
  });

  it("shows the catalog when nothing is installed yet", async () => {
    setMockInvokeHandler((command) => {
      if (command === "breeze_installed") return [];
      if (command === "breeze_catalog") {
        return [{
          repo: "https://github.com/example/copymanga",
          manifest: { uuid: "copy", name: "拷贝漫画", version: "2.0.0", describe: "示例漫画源" },
        }];
      }
      throw new Error(`unexpected command: ${command}`);
    });

    render(BreezePage, { props: { onclose: vi.fn() } });
    expect(await screen.findByText("社区漫画源")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "拷贝漫画" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "安装" })).toBeInTheDocument();
  });

  it("shows update button when catalog version differs from installed", async () => {
    setMockInvokeHandler((command) => {
      if (command === "breeze_installed") {
        return [{ uuid: "md", name: "MangaDex", version: "1.3.0", installed: true, hasScript: true }];
      }
      if (command === "breeze_catalog") {
        return [{
          repo: "https://github.com/example/mangadex",
          manifest: { uuid: "md", name: "MangaDex", version: "1.4.0", describe: "英文漫画源" },
        }];
      }
      if (command === "history_list") return [];
      throw new Error(`unexpected command: ${command}`);
    });

    render(BreezePage, { props: { onclose: vi.fn() } });
    await fireEvent.click(await screen.findByRole("button", { name: /插件源/ }));
    expect(await screen.findByRole("button", { name: "更新 v1.4.0" })).toBeInTheDocument();
  });

  it("supports cross-source search when multiple plugins are installed", async () => {
    setMockInvokeHandler((command, args = {}) => {
      if (command === "breeze_installed") {
        return [
          { uuid: "md", name: "MangaDex", version: "1.0.0", installed: true, hasScript: true },
          { uuid: "copy", name: "拷贝漫画", version: "1.0.0", installed: true, hasScript: true },
        ];
      }
      if (command === "breeze_catalog") return [];
      if (command === "history_list") return [];
      if (command === "breeze_search") {
        if (args.uuid === "md") {
          return { data: { items: [{ id: "m1", title: "作品A", cover: { url: "" }, extern: {} }], paging: { page: 1, pages: 1, total: 1, hasReachedMax: true } } };
        }
        return { data: { items: [{ id: "c1", title: "作品B", cover: { url: "" }, extern: {} }], paging: { page: 1, pages: 1, total: 1, hasReachedMax: true } } };
      }
      throw new Error(`unexpected command: ${command}`);
    });

    render(BreezePage, { props: { onclose: vi.fn() } });
    const allTab = await screen.findByRole("button", { name: /全部已装源/ });
    await fireEvent.click(allTab);
    await fireEvent.input(screen.getByLabelText("搜索漫画"), { target: { value: "作品" } });
    await fireEvent.click(screen.getByRole("button", { name: "搜索" }));

    expect(await screen.findByRole("button", { name: "查看《作品A》的详情" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "查看《作品B》的详情" })).toBeInTheDocument();
  });

  it("toggles favorites, reverses chapters, switches reader modes, and jumps chapters in reader", async () => {
    localStorage.clear();
    vi.stubGlobal("IntersectionObserver", ImmediateIntersectionObserver);
    setMockInvokeHandler((command, args = {}) => {
      if (command === "breeze_installed") {
        return [{ uuid: "md", name: "MangaDex", version: "1.0.0", installed: true, hasScript: true }];
      }
      if (command === "breeze_catalog") return [];
      if (command === "history_list") return [];
      if (command === "history_upsert") return args.item;
      if (command === "breeze_search") {
        return {
          data: {
            items: [{ id: "f1", title: "葬送的芙莉莲", cover: { url: "" }, extern: {} }],
            paging: { page: 1, pages: 1, total: 1, hasReachedMax: true },
          },
        };
      }
      if (command === "breeze_detail") {
        return {
          data: {
            normal: {
              comicInfo: { id: "f1", title: "葬送的芙莉莲", creator: { name: "山田钟人" }, description: "旅途故事", cover: { url: "" }, extern: {} },
              eps: Array.from({ length: 12 }, (_, idx) => ({
                requestId: `ch-${idx + 1}`,
                name: `第 ${idx + 1} 话`,
                order: idx + 1,
                extern: {},
              })),
            },
          },
        };
      }
      if (command === "breeze_read") {
        return {
          data: {
            comic: { title: "葬送的芙莉莲" },
            chapter: {
              pages: [
                { id: "p1", name: "1", url: "https://example.com/1.png", extern: {} },
                { id: "p2", name: "2", url: "https://example.com/2.png", extern: {} },
                { id: "p3", name: "3", url: "https://example.com/3.png", extern: {} },
              ],
            },
          },
        };
      }
      if (command === "breeze_image") return "iVBORw0KGgoAAAANSUhEUg";
      throw new Error(`unexpected command: ${command}`);
    });

    render(BreezePage, { props: { onclose: vi.fn() } });
    await fireEvent.input(await screen.findByLabelText("搜索漫画"), { target: { value: "芙莉莲" } });
    await fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await fireEvent.click(await screen.findByRole("button", { name: "查看《葬送的芙莉莲》的详情" }));

    // 收藏切换
    await fireEvent.click(await screen.findByRole("button", { name: "收藏" }));
    expect(await screen.findByRole("button", { name: "已收藏" })).toBeInTheDocument();

    // 章节倒序与筛选
    await fireEvent.click(screen.getByRole("button", { name: "正序" }));
    expect(screen.getByRole("button", { name: "倒序" })).toBeInTheDocument();
    await fireEvent.input(screen.getByLabelText("筛选详情章节"), { target: { value: "12" } });
    expect(screen.getByRole("button", { name: /第 12 话/ })).toBeInTheDocument();

    // 打开阅读器 -> 切换双页模式 -> 打开目录抽屉跳转章节
    await fireEvent.click(screen.getByRole("button", { name: /第 12 话/ }));
    expect(await screen.findByRole("dialog", { name: "葬送的芙莉莲 · 第 12 话" })).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: "双页" }));
    expect(screen.getByRole("button", { name: "双页" })).toHaveAttribute("aria-pressed", "true");
    await fireEvent.click(screen.getByRole("button", { name: "章节目录" }));
    await fireEvent.click(await screen.findByRole("button", { name: "第 1 话" }));
    expect(await screen.findByRole("dialog", { name: "葬送的芙莉莲 · 第 1 话" })).toBeInTheDocument();
  });
});
