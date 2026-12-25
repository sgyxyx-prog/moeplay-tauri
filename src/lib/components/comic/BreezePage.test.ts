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
});
