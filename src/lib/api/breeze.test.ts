import { afterEach, describe, expect, it } from "vitest";
import { clearMockInvokeHandler, setMockInvokeHandler } from "./core";
import {
  breezeCatalog,
  breezeDetail,
  breezeErrorMessage,
  breezeImage,
  breezeImageMime,
  breezeRead,
  breezeSearch,
  mergeBreezePlugins,
  normalizeBreezeCatalog,
  normalizeBreezeDetail,
  normalizeBreezeInstalled,
  normalizeBreezeRead,
  normalizeBreezeSearch,
} from "./breeze";

afterEach(() => clearMockInvokeHandler());

describe("api/breeze normalizers", () => {
  it("normalizes the community catalog and merges installed manifests", () => {
    const catalog = normalizeBreezeCatalog([
      {
        repo: "https://github.com/example/copymanga",
        manifest: {
          name: "拷贝漫画",
          uuid: "copy-uuid",
          version: "2.1.0",
          creator: "Breeze",
          describe: "示例源",
          iconUrl: "https://example.com/icon.png",
          updateUrl: "https://api.github.com/repos/example/copymanga/releases/latest",
        },
      },
      { manifest: { name: "坏条目" } },
    ]);
    expect(catalog).toHaveLength(1);
    expect(catalog[0]).toMatchObject({
      uuid: "copy-uuid",
      name: "拷贝漫画",
      version: "2.1.0",
      creator: "Breeze",
      description: "示例源",
      installed: false,
      hasScript: false,
    });

    const installed = normalizeBreezeInstalled([
      { name: "本地漫画源", uuid: "local-uuid", version: "1.0.0", installed: true, hasScript: true },
      { name: "拷贝漫画", uuid: "copy-uuid", version: "2.1.0", installed: true, hasScript: true },
    ]);
    const merged = mergeBreezePlugins(catalog, installed);
    expect(merged).toHaveLength(2);
    expect(merged.find((item) => item.uuid === "copy-uuid")).toMatchObject({
      name: "拷贝漫画",
      installed: true,
      hasScript: true,
      repo: "https://github.com/example/copymanga",
    });
    expect(merged.find((item) => item.uuid === "local-uuid")).toMatchObject({ installed: true });
  });

  it("normalizes search results from either data.items or a bare data array", () => {
    const wrapped = normalizeBreezeSearch({
      data: {
        items: [
          {
            id: "comic-1",
            title: "辉夜大小姐想让我告白",
            cover: { url: "https://example.com/cover.jpg" },
            extern: { slug: "kaguya" },
            metadata: [{ name: "标签", type: "tag", value: [{ name: "恋爱" }, "喜剧"] }],
          },
          { title: "缺少 id 的条目" },
        ],
        paging: { page: 1, pages: 4, total: 38, hasReachedMax: false },
      },
    }, "test-uuid");
    expect(wrapped.items).toHaveLength(1);
    expect(wrapped.items[0]).toMatchObject({
      id: "comic-1",
      title: "辉夜大小姐想让我告白",
      coverUrl: "https://example.com/cover.jpg",
      extern: { slug: "kaguya" },
      metadata: [{ name: "标签", values: ["恋爱", "喜剧"] }],
    });
    expect(wrapped.paging).toEqual({ page: 1, pages: 4, total: 38, hasReachedMax: false });

    const bare = normalizeBreezeSearch({
      data: [{ id: "a", title: "A", coverUrl: "javascript:alert(1)" }],
      paging: { page: 1, pages: 1, total: 1, hasReachedMax: true },
    });
    expect(bare.items[0].coverUrl).toBe("");
    expect(bare.paging.hasReachedMax).toBe(true);
  });

  it("normalizes MangaDex-shaped details including chapters and metadata", () => {
    const detail = normalizeBreezeDetail({
      data: {
        normal: {
          comicInfo: {
            id: "11354aa5",
            title: "辉夜大小姐想让我告白",
            creator: { name: "赤坂明" },
            description: "秀知院学园的学生会正副会长……",
            cover: { url: "https://example.com/cover.jpg" },
            metadata: [{ name: "状态", type: "status", value: [{ name: "连载中" }] }],
            extern: { slug: "kaguya" },
          },
          eps: [
            { requestId: "chapter-request-1", name: "第 1 话", order: 1, extern: { chapter: "1", pages: 29 } },
            { name: "缺少 requestId" },
          ],
        },
      },
    }, "mangadex");
    expect(detail).toMatchObject({
      id: "11354aa5",
      title: "辉夜大小姐想让我告白",
      creator: "赤坂明",
      coverUrl: "https://example.com/cover.jpg",
      extern: { slug: "kaguya" },
      metadata: [{ name: "状态", values: ["连载中"] }],
    });
    expect(detail.chapters).toEqual([
      {
        id: "chapter-request-1",
        name: "第 1 话",
        order: 1,
        extern: { chapter: "1", pages: 29 },
        raw: { requestId: "chapter-request-1", name: "第 1 话", order: 1, extern: { chapter: "1", pages: 29 } },
      },
    ]);
  });

  it("normalizes read pages and ignores entries without an http(s) URL", () => {
    const read = normalizeBreezeRead({
      data: {
        comic: { title: "测试漫画" },
        chapter: {
          pages: [
            { id: "p1", name: "第一页", url: "https://example.com/1.png", extern: { index: 1 } },
            { id: "p2", url: "file:///etc/passwd" },
            { id: "p3", url: "https://example.com/3.jpg" },
          ],
        },
      },
    });
    expect(read.comicTitle).toBe("测试漫画");
    expect(read.pages).toHaveLength(2);
    expect(read.pages[0]).toMatchObject({ id: "p1", name: "第一页", url: "https://example.com/1.png", extern: { index: 1 } });
    expect(read.pages[1].id).toBe("p3");
  });

  it("detects common image magic prefixes and formats error messages", () => {
    expect(breezeImageMime("iVBORw0KGgoAAA")).toBe("image/png");
    expect(breezeImageMime("/9j/4AAQ")).toBe("image/jpeg");
    expect(breezeImageMime("R0lGODlh")).toBe("image/gif");
    expect(breezeImageMime("UklGRg")).toBe("image/webp");
    expect(breezeImageMime("unknown")).toBe("image/jpeg");
    expect(breezeErrorMessage(new Error("boom"))).toBe("boom");
    expect(breezeErrorMessage("plain error")).toBe("plain error");
    expect(breezeErrorMessage({ message: "nested" })).toBe("nested");
    expect(breezeErrorMessage(null)).toBe("未知错误");
  });
});

describe("api/breeze Tauri commands", () => {
  it("passes camelCase arguments to invoke and returns a displayable image data URL", async () => {
    const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
    setMockInvokeHandler(async (cmd, args) => {
      calls.push({ cmd, args: args ?? {} });
      if (cmd === "breeze_catalog") return [];
      if (cmd === "breeze_search") return { data: { items: [], paging: { page: 2, pages: 2, total: 0, hasReachedMax: true } } };
      if (cmd === "breeze_detail") return { data: { normal: { comicInfo: { id: "c1", title: "T" }, eps: [] } } };
      if (cmd === "breeze_read") return { data: { chapter: { pages: [] } } };
      if (cmd === "breeze_image") return "iVBORw0KGgoAAA";
      return null;
    });

    await breezeCatalog(true);
    await breezeSearch("u1", "关键词", 2, { token: "x" });
    await breezeDetail("u1", "c1", { token: "y" });
    await breezeRead("u1", "c1", "ch1", { chapter: "1" });
    const image = await breezeImage("u1", "https://example.com/1.png", { chapter: "1" });

    expect(calls.map((call) => call.cmd)).toEqual([
      "breeze_catalog",
      "breeze_search",
      "breeze_detail",
      "breeze_read",
      "breeze_image",
    ]);
    expect(calls[0].args).toEqual({ refresh: true });
    expect(calls[1].args).toEqual({ uuid: "u1", keyword: "关键词", page: 2, externData: { token: "x" } });
    expect(calls[2].args).toEqual({ uuid: "u1", comicId: "c1", externData: { token: "y" } });
    expect(calls[3].args).toEqual({ uuid: "u1", comicId: "c1", chapterId: "ch1", externData: { chapter: "1" } });
    expect(calls[4].args).toEqual({ uuid: "u1", url: "https://example.com/1.png", externData: { chapter: "1" } });
    expect(image).toBe("data:image/png;base64,iVBORw0KGgoAAA");
  });

  it("supports data/relative URLs and detects plugin updates in mergeBreezePlugins", async () => {
    const { mergeBreezePlugins, normalizeBreezeCatalog, normalizeBreezeInstalled, breezeImage, clearBreezeImageCache } = await import("./breeze");
    const read = normalizeBreezeRead(
      {
        data: {
          chapter: {
            pages: [
              { id: "p1", url: "/img/1.png" },
              { id: "p2", url: "data:image/png;base64,AAAA" },
            ],
          },
        },
      },
      "https://comic.example.com/reader/",
    );
    expect(read.pages.map((p) => p.url)).toEqual([
      "https://comic.example.com/img/1.png",
      "data:image/png;base64,AAAA",
    ]);

    const merged = mergeBreezePlugins(
      normalizeBreezeCatalog([{ manifest: { uuid: "md", name: "MangaDex", version: "1.4.0" } }]),
      normalizeBreezeInstalled([{ uuid: "md", name: "MangaDex", version: "1.3.0" }]),
    );
    expect(merged[0].hasUpdate).toBe(true);
    expect(merged[0].latestVersion).toBe("1.4.0");

    clearBreezeImageCache();
    let imageCalls = 0;
    setMockInvokeHandler((cmd) => {
      if (cmd === "breeze_image") {
        imageCalls += 1;
        return "iVBORw0KGgoAAA";
      }
      return null;
    });
    const a = await breezeImage("md", "https://example.com/cache-test.png");
    const b = await breezeImage("md", "https://example.com/cache-test.png");
    expect(a).toBe(b);
    expect(imageCalls).toBe(1);
  });
});
