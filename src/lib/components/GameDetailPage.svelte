<script lang="ts">
  import { onMount } from "svelte";
  import { gsap } from "gsap";
  import { gameStore } from "../stores/games.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { uiStore } from "../stores/ui.svelte";
  import { handleBackNavigation } from "../stores/router.svelte";
  import { platformStore } from "../platform";
  import { formatPlayTime, updateCompletionStatus, updateExePath, updateGameDescription, updateGameName, updateInstallDir } from "../api";
  import type { CompletionStatus } from "../api/types";
  import type { Game } from "../stores/games.svelte";
  import { fileSrc } from "../utils";
  import { Button, Card, Dialog, Input } from "./ui";
  import { AsyncState, DetailPanel } from "./ui-v2";
  import RatingRing from "./RatingRing.svelte";
  import Icon from "./Icon.svelte";
  import CachedImage from "./CachedImage.svelte";
  import SavePanel from "./SavePanel.svelte";
  import GameNotes from "./GameNotes.svelte";
  import CompanionLaunchPopover from "./game/CompanionLaunchPopover.svelte";
  import {
    coverOf,
    developerOf,
    gameRating,
    gameTotalSeconds,
    heroImageOf,
    originalNameOf,
    platformOf,
    publisherOf,
    releaseYearOf,
    tagsOf,
  } from "../utils/game";

  let game = $derived(gameStore.selectedGame);
  // 资料不完整：封面 / 开发商 / 发售年份任一缺失（多为刮削失败或详情补全失败的痕迹）
  const profileIncomplete = $derived(!!game && (!game.cover || !game.developer || !game.release_year));
  let galleryEl = $state<HTMLElement>();
  const currentArt = $derived(fileSrc(heroImageOf(game)) ?? "");
  const coverSource = $derived(coverOf(game));
  const screenshots = $derived.by(() => {
    if (!game) return [];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const s of game.screenshots ?? []) {
      if (!s) continue;
      const u = fileSrc(s) ?? s;
      if (u && !seen.has(u)) { seen.add(u); out.push(u); }
    }
    return out;
  });
  const originalName = $derived(originalNameOf(game));
  const developer = $derived(developerOf(game));
  const publisher = $derived(publisherOf(game));
  const rating = $derived(gameRating(game));
  const releaseYear = $derived(releaseYearOf(game)?.toString() ?? "----");
  const playTime = $derived(formatPlayTime(gameTotalSeconds(game)));
  const platform = $derived(platformOf(game));
  const detailTags = $derived(tagsOf(game));
  const saveDirOf = (g: Game) => g.save_data?.save_dir ?? "";
  const achievementTotal = $derived(game?.play_tracker?.achievements_total ?? 0);
  const achievementUnlocked = $derived(game?.play_tracker?.achievements_unlocked ?? 0);
  const achievementPercent = $derived(achievementTotal > 0 ? Math.round((achievementUnlocked / achievementTotal) * 100) : 0);
  const privateReview = $derived(game?.play_tracker?.review?.trim() ?? "");
  const archiveFacts = $derived.by(() => {
    if (!game) return [] as Array<{ label: string; value: string }>;
    const facts = [
      { label: "开发", value: developer || "" },
      { label: "发行", value: publisher || "" },
      { label: "引擎", value: game.metadata?.engine || game.engine || "" },
      { label: "系列", value: game.metadata?.series || "" },
      { label: "发售", value: game.metadata?.release_date || releaseYear },
      { label: "分级", value: game.metadata?.age_rating || "" },
      { label: "语言", value: (game.metadata?.languages || []).slice(0, 3).join(" / ") },
      { label: "首次游玩", value: game.play_tracker?.first_played ? sessionDate(game.play_tracker.first_played) : "" },
      { label: "完成次数", value: game.play_tracker?.completion_count ? `${game.play_tracker.completion_count} 次` : "" },
    ];
    return facts.filter((fact) => fact.value);
  });
  const recentSessions = $derived.by(() =>
    [...(game?.play_tracker?.sessions ?? [])]
      .sort((a, b) => new Date(b.start_time).getTime() - new Date(a.start_time).getTime())
      .slice(0, 3)
  );

  const isFavorite = $derived(Boolean(game?.favorite));
  const currentCompletionStatus = $derived<CompletionStatus>((game?.play_tracker?.completion_status as CompletionStatus | undefined) ?? "not_started");
  const COMPLETION_OPTIONS: ReadonlyArray<{ value: CompletionStatus; label: string }> = [
    { value: "not_started", label: "未开玩" },
    { value: "plan_to_play", label: "计划游玩" },
    { value: "playing", label: "游玩中" },
    { value: "completed", label: "已通关" },
    { value: "replaying", label: "二周目" },
    { value: "on_hold", label: "搁置" },
    { value: "dropped", label: "放弃" },
  ];
  let lightboxIndex = $state<number | null>(null);
  let statusBusy = $state(false);
  let favBusy = $state(false);

  async function handleToggleFavorite() {
    if (!game || favBusy) return;
    favBusy = true;
    try {
      await gameStore.toggleFavorite(game.id);
    } catch (e) {
      uiStore.notify(`收藏操作失败：${e}`, "error");
    } finally {
      favBusy = false;
    }
  }

  async function handleCompletionChange(event: Event) {
    if (!game || statusBusy) return;
    const nextStatus = (event.currentTarget as HTMLSelectElement).value as CompletionStatus;
    statusBusy = true;
    try {
      await updateCompletionStatus(game.id, nextStatus);
      await gameStore.load();
      const label = COMPLETION_OPTIONS.find((opt) => opt.value === nextStatus)?.label ?? nextStatus;
      uiStore.notify(`已更新游玩状态为「${label}」`, "success");
    } catch (e) {
      uiStore.notify(`更新状态失败：${e}`, "error");
    } finally {
      statusBusy = false;
    }
  }

  async function handleCopyPath() {
    const targetPath = game?.install_dir || game?.exe_path || "";
    if (!targetPath) return;
    try {
      await navigator.clipboard.writeText(targetPath);
      uiStore.notify("路径已复制到剪贴板", "success");
    } catch {
      uiStore.notify("复制路径失败", "error");
    }
  }

  function openLightbox(index: number) {
    if (screenshots.length === 0) return;
    lightboxIndex = Math.max(0, Math.min(screenshots.length - 1, index));
  }

  function closeLightbox() {
    lightboxIndex = null;
  }

  function stepLightbox(delta: number) {
    if (lightboxIndex === null || screenshots.length === 0) return;
    lightboxIndex = (lightboxIndex + delta + screenshots.length) % screenshots.length;
  }

  function handleLightboxKeydown(event: KeyboardEvent) {
    if (lightboxIndex === null) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      closeLightbox();
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      stepLightbox(-1);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      stepLightbox(1);
    }
  }

  function sessionDate(value: string): string {
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return value || "未记录";
    return date.toLocaleDateString(i18n.locale, { month: "2-digit", day: "2-digit" });
  }

  onMount(() => {
    const reduce =
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ||
      document.documentElement.dataset.motion === "reduce";
    const node = galleryEl;
    if (reduce || !node) return;
    const ctx = gsap.context(() => {
      gsap.from(node.querySelectorAll(".shot"), {
        opacity: 0,
        y: 12,
        duration: 0.45,
        ease: "power2.out",
        stagger: { each: 0.04, from: "center" },
      });
    }, node);
    return () => ctx.revert();
  });

  async function handleLaunch() {
    if (!game) return;
    const launched = await gameStore.launchWithResult(game.id);
    if (launched) {
      uiStore.notify(`正在启动 ${game.name}...`, "info");
    } else {
      uiStore.notify(`启动失败，请检查 ${game.name} 的启动路径`, "error");
    }
  }

  async function handleLaunchJP() {
    if (!game) return;
    try {
      await gameStore.launchJP(game.id);
      uiStore.notify(`正在日区启动 ${game.name}...`, "info");
    } catch (e) {
      uiStore.notify(`日区启动失败：${e}`, "error");
    }
  }

  function closeDetail() {
    handleBackNavigation();
  }

  function handleScrape() {
    if (!game) return;
    uiStore.openScrapeDialog(game.id);
  }

  // ── 内联编辑 ──
  let isEditing = $state(false);
  let editName = $state("");
  let editDesc = $state("");
  let editExePath = $state("");
  let isSaving = $state(false);

  function openEdit() {
    if (!game) return;
    editName = game.name ?? "";
    editDesc = game.description ?? "";
    editExePath = game.exe_path ?? "";
    isEditing = true;
  }

  function executableParent(path: string): string | null {
    const value = path.trim();
    const separator = Math.max(value.lastIndexOf("\\"), value.lastIndexOf("/"));
    return separator > 0 ? value.slice(0, separator) : null;
  }

  async function saveEdit() {
    if (!game || isSaving) return;
    const nextName = editName.trim();
    const nextDescription = editDesc.trim();
    const nextExePath = editExePath.trim();
    if (!nextName) {
      uiStore.notify("游戏名称不能为空", "error");
      return;
    }
    if (!nextExePath) {
      uiStore.notify("启动路径不能为空", "error");
      return;
    }

    isSaving = true;
    try {
      // Use field-level commands so an old detail snapshot cannot overwrite new
      // play sessions, scrape metadata or other background updates.
      if (nextName !== game.name) await updateGameName(game.id, nextName);
      if (nextDescription !== (game.description ?? "").trim()) {
        await updateGameDescription(game.id, nextDescription || null);
      }
      if (nextExePath !== game.exe_path) {
        await updateExePath(game.id, nextExePath);
        const nextInstallDir = executableParent(nextExePath);
        if (nextInstallDir && nextInstallDir !== game.install_dir) {
          await updateInstallDir(game.id, nextInstallDir);
        }
      }
      await gameStore.load();
      isEditing = false;
      uiStore.notify("游戏信息已保存，新的启动路径已生效", "success");
    } catch (e) {
      uiStore.notify(`保存失败：${e}`, "error");
    } finally {
      isSaving = false;
    }
  }
</script>

<svelte:window onkeydowncapture={handleLightboxKeydown} />

<DetailPanel
  open
  title={game?.name ?? i18n.t("gamedetail.missing_title")}
  description={game ? [developer, releaseYear !== "----" ? releaseYear : "", platform].filter(Boolean).join(" · ") : i18n.t("gamedetail.missing_desc")}
  onClose={closeDetail}
  side="right"
  size="lg"
  initialFocus=".game-detail-primary"
  returnFocus={false}
  class="game-detail-panel"
>
  {#if game}
    <section class="detail-page" data-testid="game-detail-page" data-game-id={game.id}>
      <div class="hero">
        {#if currentArt}<div class="bg-layer" style={`background-image: url("${currentArt}")`}></div>{/if}
        <div class="hero-scrim"></div>

        <aside class="hero-contact-sheet" aria-label={i18n.t("gamedetail.visual_archive_aria")}>
          <span class="contact-label">画面索引</span>
          <div class="contact-grid">
            {#each screenshots.slice(0, 3) as shot, index}
              <figure class:contact-wide={index === 0}>
                <button type="button" class="shot-trigger" aria-label={`预览截图 ${index + 1}`} onclick={() => openLightbox(index)}>
                  <img src={shot} alt={i18n.t("gamedetail.visual_archive_alt", { name: game.name, index: index + 1 })} loading={index === 0 ? "eager" : "lazy"} />
                </button>
              </figure>
            {/each}
            {#if screenshots.length === 0 && coverSource}
              <figure class="contact-wide"><CachedImage source={coverSource} cacheKey={`detail-contact-${game.id}`} alt={i18n.t("gamedetail.cover_alt", { name: game.name })} loading="eager" /></figure>
            {/if}
          </div>
          <i class="vf-corner tl" aria-hidden="true"></i>
          <i class="vf-corner tr" aria-hidden="true"></i>
          <i class="vf-corner bl" aria-hidden="true"></i>
          <i class="vf-corner br" aria-hidden="true"></i>
        </aside>

        <div class="hero-floor">
          <div class="poster">
            <div class="poster-frame">
              {#if coverSource}
                <CachedImage source={coverSource} cacheKey={`detail-cover-${game.id}`} alt={i18n.t("gamedetail.cover_alt", { name: game.name })} loading="eager" />
              {:else}
                <span class="poster-letter">{game.name?.trim()?.[0]?.toUpperCase() ?? "?"}</span>
              {/if}
            </div>
          </div>

          <div class="hero-info">
            {#if originalName}<p class="orig-name">{originalName}</p>{/if}
            <p class="hero-title">{game.name}</p>
            <p class="meta-line">
              {#if developer && developer !== "未知社团"}<span>{developer}</span><span class="meta-sep" aria-hidden="true">·</span>{/if}
              {#if publisher && publisher !== developer}<span>{publisher}</span><span class="meta-sep" aria-hidden="true">·</span>{/if}
              <span class="num">{releaseYear}</span>
              <span class="meta-sep" aria-hidden="true">·</span>
              <span class="num">{playTime}</span>
              {#if platform}<span class="meta-sep" aria-hidden="true">·</span><span>{platform}</span>{/if}
              {#if rating > 0}<span class="meta-sep" aria-hidden="true">·</span><span class="num">{rating.toFixed(1)} 分</span>{/if}
            </p>

            {#if detailTags.length}
              <div class="tags" aria-label="标签">
                {#each detailTags.slice(0, 6) as tag, index}
                  <span class="tag-text" class:is-lead={index === 0}>{tag}</span>
                {/each}
              </div>
            {/if}

            <div class="actions" data-gamepad-group>
              {#if platformStore.capabilities.gameLaunch}
                <Button class="game-detail-primary" press={handleLaunch} gamepadActivate="启动游戏">{i18n.t("gamedetail.launch")}</Button>
                <Button variant="secondary" class="game-detail-secondary" press={handleLaunchJP} gamepadActivate="日语环境启动">{i18n.t("gamedetail.launch_jp")}</Button>
                <CompanionLaunchPopover gameId={game.id} />
              {:else}
                <div class="mobile-companion-note" role="status">
                  <Icon name="smartphone" size={18} />
                  <span>{i18n.t("gamedetail.mobile_note")}</span>
                </div>
              {/if}
              {#if profileIncomplete}
                <span class="profile-incomplete-badge" role="status">资料不完整 · 点击刮削补全</span>
              {/if}
              <button
                type="button"
                class="detail-fav-btn"
                class:is-fav={isFavorite}
                aria-pressed={isFavorite}
                aria-label={isFavorite ? "取消收藏" : "收藏游戏"}
                disabled={favBusy}
                onclick={() => void handleToggleFavorite()}
              >
                <Icon name={isFavorite ? "heartFill" : "heart"} size={15} />
                <span>{isFavorite ? "已收藏" : "收藏"}</span>
              </button>
              <label class="status-pill-select">
                <span class="sr-only">游玩状态</span>
                <select
                  aria-label="游玩状态"
                  value={currentCompletionStatus}
                  disabled={statusBusy}
                  onchange={(e) => void handleCompletionChange(e)}
                >
                  {#each COMPLETION_OPTIONS as opt (opt.value)}
                    <option value={opt.value}>{opt.label}</option>
                  {/each}
                </select>
              </label>
              {#if game.install_dir || game.exe_path}
                <Button variant="ghost" class="game-detail-quiet" press={() => void handleCopyPath()}>
                  <Icon name="folder" size={14} />复制路径
                </Button>
              {/if}
              <Button variant="secondary" class="game-detail-secondary" press={handleScrape} gamepadActivate="抓取元数据" gamepadSecondaryAction>{i18n.t("button.scrape")}</Button>
              <Button variant="ghost" class="game-detail-quiet" press={openEdit} gamepadActivate="编辑档案">{i18n.t("gamedetail.edit")}</Button>
            </div>
          </div>

          {#if rating > 0}<div class="hero-rating"><RatingRing value={rating} max={10} size={68} /></div>{/if}
        </div>
      </div>

      <div class="body">
        <section class="editorial-dossier" aria-label="作品档案">
          <div class="dossier-index"><strong>{i18n.t("gamedetail.synopsis_title")}</strong></div>
          <p class="desc">{game.description || i18n.t("gamedetail.synopsis_empty")}</p>
          {#if archiveFacts.length}
            <dl class="archive-facts">
              {#each archiveFacts as fact}<div><dt>{fact.label}</dt><dd>{fact.value}</dd></div>{/each}
            </dl>
          {/if}
          {#if privateReview}
            <blockquote class="private-review">
              <span>个人短评</span>
              <p>{privateReview}</p>
              {#if rating > 0}<footer>个人评分 {rating.toFixed(1)} / 10</footer>{/if}
            </blockquote>
          {/if}
        </section>

        {#if screenshots.length}
          <section class="gallery" bind:this={galleryEl} aria-label={i18n.t("gamedetail.screenshots_aria")}>
            <div class="gallery-track">
              {#each screenshots.slice(0, 12) as shot, index}
                <figure class="shot">
                  <button type="button" class="shot-trigger" aria-label={`放大查看截图 ${index + 1}`} onclick={() => openLightbox(index)}>
                    <img src={shot} alt={i18n.t("gamedetail.screenshot_alt", { name: game.name, index: index + 1 })} loading="lazy" />
                  </button>
                </figure>
              {/each}
              {#if screenshots.length > 12}
                <button type="button" class="shot-more" onclick={() => openLightbox(12)}>+{screenshots.length - 12} 张截图</button>
              {/if}
            </div>
          </section>
        {/if}

        <section class="panels" aria-label={i18n.t("gamedetail.panels_aria")}>
          <SavePanel gameId={game.id} saveDir={saveDirOf(game)} compact />

          <Card class="panel" padding="none">
            <div class="panel-head"><h3>{i18n.t("gamedetail.achievements_title")}</h3></div>
            <div class="panel-body">
              <div class="achieve-row"><div class="achieve-nums"><b>{achievementTotal ? `${achievementPercent}%` : "--"}</b><span>{achievementUnlocked} / {achievementTotal}</span></div></div>
              <div class="achieve-bar" aria-label={i18n.t("gamedetail.achievements_progress_aria", { percent: achievementPercent })}><i style={`width:${achievementPercent}%`}></i></div>
              <p class="panel-note">{achievementTotal ? i18n.t("gamedetail.achievements_note") : i18n.t("gamedetail.achievements_none")}</p>
            </div>
          </Card>

          <Card class="panel" padding="none">
            <div class="panel-head"><h3>{i18n.t("gamedetail.sessions_title")}</h3></div>
            <div class="panel-body">
              {#if recentSessions.length}
                <div class="session-list">
                  {#each recentSessions as session}
                    <div class="session-row">
                      <span class="session-date">{sessionDate(session.start_time)}</span>
                      <b class="session-dur">{formatPlayTime(session.duration_seconds)}</b>
                      <small>{session.notes || (session.end_time ? "已结束" : "进行中")}</small>
                    </div>
                  {/each}
                </div>
              {:else}<p class="panel-note">{i18n.t("gamedetail.sessions_empty")}</p>{/if}
            </div>
          </Card>
        </section>

        <GameNotes gameId={game.id} />
      </div>

      <Dialog open={isEditing} onClose={() => isEditing = false} title={i18n.t("gamedetail.edit_title", { name: game.name })}>
        <div class="edit-panel">
          <header class="edit-header">
            <h3>{i18n.t("gamedetail.edit_title", { name: game.name })}</h3>
            <button class="edit-close" onclick={() => isEditing = false} aria-label={i18n.t("gamedetail.edit_close_aria")}><Icon name="x" size={18} /></button>
          </header>
          <div class="edit-body">
            <div class="edit-field"><label for="edit-name">{i18n.t("gamedetail.edit_name")}</label><Input id="edit-name" bind:value={editName} /></div>
            <div class="edit-field"><label for="edit-exe">{i18n.t("gamedetail.edit_exe")}</label><Input id="edit-exe" class="mono" bind:value={editExePath} /></div>
            <div class="edit-field"><label for="edit-desc">{i18n.t("gamedetail.edit_desc")}</label><textarea id="edit-desc" bind:value={editDesc} rows={5}></textarea></div>
          </div>
          <footer class="edit-footer">
            <Button press={saveEdit} disabled={isSaving} gamepadActivate="保存档案">{isSaving ? i18n.t("gamedetail.edit_saving") : i18n.t("gamedetail.edit_save")}</Button>
            <Button variant="ghost" press={() => isEditing = false}>{i18n.t("button.cancel")}</Button>
          </footer>
        </div>
      </Dialog>

      {#if lightboxIndex !== null && screenshots[lightboxIndex]}
        <div class="lightbox-overlay" role="dialog" aria-modal="true" tabindex="-1" aria-label="游戏截图预览">
          <header class="lightbox-bar">
            <div class="lightbox-title">
              <strong>{game.name}</strong>
              <span>{lightboxIndex + 1} / {screenshots.length}</span>
            </div>
            <button type="button" class="lightbox-close" aria-label="关闭截图预览" onclick={closeLightbox}>
              <Icon name="x" size={18} />
            </button>
          </header>
          <div class="lightbox-stage">
            {#if screenshots.length > 1}
              <button type="button" class="lightbox-nav prev" aria-label="上一张截图" onclick={() => stepLightbox(-1)}>
                <Icon name="chevronLeft" size={22} />
              </button>
            {/if}
            <img src={screenshots[lightboxIndex]} alt={`${game.name} 截图 ${lightboxIndex + 1}`} />
            {#if screenshots.length > 1}
              <button type="button" class="lightbox-nav next" aria-label="下一张截图" onclick={() => stepLightbox(1)}>
                <Icon name="chevronRight" size={22} />
              </button>
            {/if}
          </div>
          {#if screenshots.length > 1}
            <div class="lightbox-strip" aria-label="截图缩略图">
              {#each screenshots as thumb, idx (thumb + idx)}
                <button
                  type="button"
                  class:is-active={idx === lightboxIndex}
                  aria-label={`跳转到第 ${idx + 1} 张截图`}
                  onclick={() => (lightboxIndex = idx)}
                >
                  <img src={thumb} alt="" loading="lazy" />
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </section>
  {:else}
    <AsyncState
      state="error"
      title={i18n.t("gamedetail.missing_title")}
      description={i18n.t("gamedetail.missing_desc")}
      primaryAction={{ label: i18n.t("gamedetail.back_to_library"), onSelect: closeDetail }}
      class="game-detail-missing"
    />
  {/if}
</DetailPanel>

<style>
  :global(.game-detail-panel .v2-detail-panel__body) { padding: 0; background: var(--bg-deep); }
  .profile-incomplete-badge {
    align-self: center;
    padding: 4px 10px;
    border-radius: 2px;
    border: 1px solid color-mix(in srgb, #c9a15a 42%, transparent);
    color: #c9a15a;
    font: 400 11.5px/1.2 var(--v2-font-body, var(--font-ui));
    letter-spacing: 0.02em;
    background: transparent;
  }
  :global(.game-detail-panel.v2-detail-panel) { top: 60px; height: calc(100vh - 60px); width: 100vw; min-width: 100vw; border-left: 0; background: var(--bg-deep); box-shadow: none; }
  :global(.game-detail-panel .v2-detail-panel__header) { min-height: 52px; padding: 10px 28px; background: var(--bg-deep); border-bottom: 1px solid var(--border); backdrop-filter: none; -webkit-backdrop-filter: none; }
  :global(.game-detail-panel .v2-detail-panel__title) { font: 500 13px/1.2 var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif); letter-spacing: 0.01em; text-transform: none; color: var(--text-primary); }
  :global(.game-detail-panel .v2-detail-panel__description) { font-size: 11.5px; color: var(--text-muted); }
  :global(.game-detail-missing) { min-height: 60vh; }

  /* ── Page scaffold ── */
  .detail-page {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: visible;
    background: var(--bg-deep);
    color: var(--text-primary);
  }

  /* ── Background art ── */
  .bg-layer {
    position: absolute;
    inset: 0;
    opacity: 0.88;
    background-size: cover;
    background-position: center 25%;
    animation: detailBgIn 0.45s ease both;
  }
  @keyframes detailBgIn { from { opacity: 0; } to { opacity: 0.88; } }

  /* ── Hero ── */
  .hero {
    position: relative;
    min-height: max(54vh, 420px);
    display: flex;
    align-items: flex-end;
  }

  .hero-scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(180deg,
        color-mix(in srgb, var(--bg-deep) 24%, transparent) 0%,
        color-mix(in srgb, var(--bg-deep) 36%, transparent) 38%,
        color-mix(in srgb, var(--bg-deep) 78%, transparent) 72%,
        var(--bg-deep) 100%
      ),
      linear-gradient(90deg,
        color-mix(in srgb, var(--bg-deep) 72%, transparent) 0%,
        color-mix(in srgb, var(--bg-deep) 28%, transparent) 48%,
        transparent 78%
      );
    pointer-events: none;
  }

  .hero-contact-sheet {
    position: absolute;
    z-index: 2;
    top: clamp(24px, 4vh, 48px);
    right: clamp(28px, 4vw, 64px);
    width: min(30vw, 440px);
    display: grid;
    gap: 8px;
  }
  .vf-corner { position: absolute; z-index: 3; width: 12px; height: 12px; pointer-events: none; }
  .vf-corner.tl { top: 20px; left: -4px; border-top: 1.5px solid var(--accent, #e8557f); border-left: 1.5px solid var(--accent, #e8557f); }
  .vf-corner.tr { top: 20px; right: -4px; border-top: 1.5px solid var(--accent, #e8557f); border-right: 1.5px solid var(--accent, #e8557f); }
  .vf-corner.bl { bottom: -4px; left: -4px; border-bottom: 1.5px solid var(--accent, #e8557f); border-left: 1.5px solid var(--accent, #e8557f); }
  .vf-corner.br { bottom: -4px; right: -4px; border-bottom: 1.5px solid var(--accent, #e8557f); border-right: 1.5px solid var(--accent, #e8557f); }
  .shot-trigger { display: block; width: 100%; height: 100%; padding: 0; border: 0; background: transparent; cursor: zoom-in; }
  .shot-more {
    flex: 0 0 auto; min-width: 140px; border: 1px dashed var(--border-hover); border-radius: 4px;
    background: var(--bg-elev); color: var(--text-primary); font-size: 13px; cursor: pointer;
  }
  .shot-more:hover { border-color: var(--accent, #e8557f); }
  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }
  .detail-fav-btn {
    display: inline-flex; align-items: center; gap: 6px; min-height: 36px; padding: 0 14px;
    border: 1px solid var(--border); border-radius: 2px; background: transparent;
    color: var(--text-primary); font-size: 13px; font-weight: 500; cursor: pointer;
    transition: border-color 160ms ease, background 160ms ease, color 160ms ease;
  }
  .detail-fav-btn.is-fav {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 65%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 16%, transparent);
    color: var(--accent, #e8557f);
  }
  .detail-fav-btn:hover:not(:disabled) { border-color: var(--accent, #e8557f); }
  .status-pill-select select {
    min-height: 36px; padding: 0 12px; border: 1px solid var(--border); border-radius: 2px;
    background: var(--bg-elev); color: var(--text-primary); font: 500 13px/1 var(--v2-font-body, var(--font-ui));
    cursor: pointer; outline: none;
  }
  .status-pill-select select:focus { border-color: var(--accent, #e8557f); }
  .lightbox-overlay {
    position: fixed; inset: 0; z-index: 120; display: grid; grid-template-rows: auto minmax(0, 1fr) auto;
    background: rgba(5, 7, 12, 0.94); backdrop-filter: blur(18px); color: #f2f4f8;
  }
  .lightbox-bar {
    display: flex; align-items: center; justify-content: space-between; gap: 12px;
    padding: 14px 20px; border-bottom: 1px solid rgba(255, 255, 255, 0.1);
  }
  .lightbox-title { display: flex; align-items: baseline; gap: 12px; min-width: 0; }
  .lightbox-title strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 15px; }
  .lightbox-title span { color: var(--accent, #e8557f); font: 600 12px/1 var(--font-mono, monospace); font-variant-numeric: tabular-nums; }
  .lightbox-close, .lightbox-nav {
    display: grid; place-items: center; width: 40px; height: 40px;
    border: 1px solid rgba(255, 255, 255, 0.18); border-radius: 50%;
    background: rgba(17, 21, 31, 0.8); color: #fff; cursor: pointer;
  }
  .lightbox-close:hover, .lightbox-nav:hover { border-color: var(--accent, #e8557f); }
  .lightbox-stage { position: relative; display: grid; place-items: center; padding: 20px 68px; min-height: 0; overflow: hidden; }
  .lightbox-stage img { max-width: 100%; max-height: 100%; object-fit: contain; border-radius: 4px; box-shadow: 0 24px 60px rgba(0, 0, 0, 0.6); }
  .lightbox-nav { position: absolute; top: 50%; transform: translateY(-50%); }
  .lightbox-nav.prev { left: 16px; }
  .lightbox-nav.next { right: 16px; }
  .lightbox-strip {
    display: flex; align-items: center; justify-content: center; gap: 8px;
    padding: 10px 18px 16px; overflow-x: auto; border-top: 1px solid rgba(255, 255, 255, 0.08);
  }
  .lightbox-strip button {
    flex: 0 0 auto; width: 84px; height: 48px; padding: 0; overflow: hidden;
    border: 2px solid transparent; border-radius: 4px; background: #111; opacity: 0.58; cursor: pointer;
  }
  .lightbox-strip button.is-active, .lightbox-strip button:hover { opacity: 1; border-color: var(--accent, #e8557f); }
  .lightbox-strip img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .contact-label { color: var(--text-muted); font: 400 11px/1.2 var(--v2-font-body, var(--font-ui)); letter-spacing: 0.08em; }
  .contact-grid { display: grid; grid-template-columns: 1.45fr .75fr; grid-template-rows: repeat(2, minmax(56px, 1fr)); gap: 4px; height: clamp(128px, 22vh, 220px); padding: 4px; border: 1px solid var(--border); border-radius: 2px; background: color-mix(in srgb, var(--bg-deep) 88%, transparent); }
  .contact-grid figure { min-width: 0; min-height: 0; margin: 0; overflow: hidden; border-radius: 1px; background: var(--bg-surface, var(--bg-elev)); }
  .contact-grid .contact-wide { grid-row: 1 / span 2; }
  .contact-grid img, .contact-grid :global(.cached-image) { width: 100%; height: 100%; display: block; object-fit: cover; filter: saturate(.9) contrast(1.02); transition: opacity .25s ease; }
  .contact-grid figure:hover img, .contact-grid figure:hover :global(.cached-image) { opacity: 0.92; }

  .hero-floor {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: flex-end;
    gap: 36px;
    width: 100%;
    padding: 0 clamp(28px, 4vw, 64px) 40px;
  }

  /* ── Poster ── */
  .poster { flex-shrink: 0; }

  .poster-frame {
    width: 186px;
    aspect-ratio: 3 / 4;
    border-radius: 2px;
    overflow: hidden;
    border: 1px solid var(--border);
    box-shadow: none;
    background: var(--bg-surface, var(--bg-elev));
    transition: border-color 180ms ease;
  }
  .poster-frame:hover {
    border-color: var(--border-hover, var(--text-primary));
  }

  .poster-frame :global(.cached-image) {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .poster-letter {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--text-muted);
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 52px;
    font-weight: 500;
    background: var(--bg-surface, var(--bg-elev));
  }

  /* ── Hero info ── */
  .hero-info {
    flex: 1;
    min-width: 0;
    padding-bottom: 2px;
  }

  .orig-name {
    font-family: var(--v2-font-heading, var(--font-jp));
    color: var(--text-muted);
    font-size: 13px;
    margin: 0 0 6px;
    line-height: 1.35;
  }

  .hero-title {
    display: -webkit-box;
    max-width: min(100%, 44rem);
    overflow: hidden;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: clamp(28px, 3.6vw, 48px);
    font-weight: 500;
    line-height: 1.12;
    letter-spacing: -0.02em;
    color: var(--text-primary);
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    margin: 0;
  }

  .meta-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    margin: 14px 0 0;
    color: var(--text-secondary);
    font: 400 13.5px/1.4 var(--v2-font-body, var(--font-ui));
  }

  .meta-line .num {
    font-variant-numeric: tabular-nums;
    color: var(--text-primary);
  }

  .meta-sep {
    color: var(--text-muted);
    user-select: none;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 12px;
  }

  .tag-text {
    color: var(--text-muted);
    font: 400 12px/1.3 var(--v2-font-body, var(--font-ui));
    padding: 0;
    border: 0;
    background: transparent;
  }

  .tag-text.is-lead {
    color: var(--text-primary);
    border-bottom: 1px solid var(--border-hover, var(--border));
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-top: clamp(16px, 2.4vh, 24px);
  }

  .actions :global(.ui-button) {
    border-radius: 2px;
    box-shadow: none;
    transform: none;
    font-family: var(--v2-font-body, var(--font-ui));
    letter-spacing: 0.02em;
  }

  .actions :global(.ui-button.game-detail-primary) {
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent, #e8557f) 88%, #000), var(--accent, #e8557f));
    border: 1px solid var(--accent, #e8557f);
    color: #fff;
    font-weight: 600;
    padding-inline: 24px;
    box-shadow: 0 10px 26px -12px color-mix(in srgb, var(--accent, #e8557f) 75%, transparent);
  }

  .actions :global(.ui-button.game-detail-primary:hover:not(:disabled)) {
    filter: brightness(1.08);
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent, #e8557f) 88%, #000), var(--accent, #e8557f));
    border-color: var(--accent, #e8557f);
    transform: translateY(-1px);
    box-shadow: 0 14px 30px -10px color-mix(in srgb, var(--accent, #e8557f) 82%, transparent);
  }

  .actions :global(.ui-button.game-detail-secondary) {
    background: transparent;
    border: 1px solid var(--border);
    color: var(--text-primary);
    font-weight: 450;
  }

  .actions :global(.ui-button.game-detail-secondary:hover:not(:disabled)) {
    background: transparent;
    border-color: var(--border-hover, var(--text-primary));
    transform: none;
  }

  .actions :global(.ui-button.game-detail-quiet) {
    background: transparent;
    border: 0;
    border-bottom: 1px solid transparent;
    border-radius: 0;
    color: var(--text-secondary);
    padding-inline: 6px;
    font-weight: 450;
  }

  .actions :global(.ui-button.game-detail-quiet:hover:not(:disabled)) {
    background: transparent;
    color: var(--text-primary);
    border-bottom-color: var(--border-hover, var(--text-primary));
    transform: none;
  }

  @media (max-height: 680px) {
    .hero-title { font-size: clamp(22px, 2.8vw, 34px); }
    .tags { margin-top: 8px; max-height: 26px; overflow: hidden; }
    .actions { margin-top: 12px; }
  }

  /* ── Hero rating ── */
  .hero-rating {
    flex-shrink: 0;
    align-self: flex-end;
    margin-bottom: 4px;
  }

  /* ── Body ── */
  .body {
    position: relative;
    z-index: 1;
    padding: 0 clamp(28px, 4vw, 64px) 56px;
    background: var(--bg-deep);
  }

  .desc {
    color: var(--text-secondary);
    font-size: 14.5px;
    line-height: 1.85;
    max-width: 68ch;
    margin: 0;
  }

  /* ── Screenshot gallery ── */
  .gallery { margin: 36px 0 40px; }

  .gallery-track {
    display: flex;
    gap: 14px;
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    padding-bottom: 8px;
    -webkit-overflow-scrolling: touch;
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
  }
  .gallery-track::-webkit-scrollbar { height: 4px; }
  .gallery-track::-webkit-scrollbar-thumb { background: var(--border); border-radius: 0; }
  .gallery-track::-webkit-scrollbar-track { background: transparent; }

  .shot {
    flex-shrink: 0;
    width: min(46vw, 520px);
    aspect-ratio: 16 / 9;
    border-radius: 2px;
    overflow: hidden;
    border: 1px solid var(--border);
    scroll-snap-align: start;
    margin: 0;
    box-shadow: none;
    transition: border-color 180ms ease;
  }
  .shot:hover {
    border-color: var(--accent, #e8557f);
  }

  .shot img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: transform 240ms ease;
  }
  .shot:hover img { transform: scale(1.04); }

  /* ── Panels ── */
  .panels {
    display: grid;
    grid-template-columns: 1.2fr 0.8fr 1fr;
    gap: 28px 36px;
    margin-bottom: 36px;
  }

  :global(.ui-card.panel) {
    border: 0;
    border-top: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  :global(.ui-card.panel:hover) {
    border-color: var(--border-hover, var(--border));
  }

  .panel-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: 18px 0 0;
  }

  .panel-head h3 {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 16px;
    font-weight: 500;
    color: var(--text-primary);
    margin: 0;
  }

  .panel-body { padding: 14px 0 8px; }

  .panel-note {
    margin: 12px 0 0;
    font-size: 12.5px;
    line-height: 1.6;
    color: var(--text-muted);
  }

  /* ── Achievement ── */
  .achieve-row {
    margin-bottom: 12px;
  }

  .achieve-nums b {
    display: block;
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-variant-numeric: tabular-nums;
    font-size: 32px;
    font-weight: 500;
    color: var(--text-primary);
    line-height: 1;
  }

  .achieve-nums span {
    display: block;
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--text-muted);
    margin-top: 6px;
  }

  .achieve-bar {
    height: 2px;
    border-radius: 0;
    background: var(--border);
    overflow: hidden;
  }

  .achieve-bar i {
    display: block;
    height: 100%;
    border-radius: 0;
    background: var(--text-primary);
    transition: width 0.5s cubic-bezier(0.2, 0, 0, 1);
  }

  /* ── Sessions ── */
  .session-list { display: grid; gap: 0; }

  .session-row {
    display: grid;
    grid-template-columns: 52px auto 1fr;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-radius: 0;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--border);
    transition: border-color 140ms ease;
  }
  .session-row:hover { border-bottom-color: var(--border-hover, var(--text-primary)); }

  .session-date {
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--text-muted);
  }

  .session-dur {
    font-variant-numeric: tabular-nums;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .session-row small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-secondary);
    font-size: 12px;
  }

  /* ── Responsive ── */
  @media (max-width: 960px) {
    .hero-contact-sheet { width: min(38vw, 360px); }
    .hero-floor {
      flex-direction: column;
      align-items: flex-start;
      padding: 0 24px 32px;
      gap: 20px;
    }
    .poster-frame { width: 148px; }
    .hero-rating { align-self: flex-start; }
    .body { padding: 0 24px 40px; }
    .panels { grid-template-columns: 1fr; gap: 24px; }
    .shot { width: min(72vw, 380px); }
  }
  @media (max-width: 720px) {
    .hero-contact-sheet { display: none; }
  }

  /* ── Edit dialog ── */
  .edit-panel {
    width: min(520px, 90vw);
    max-height: 80vh;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--bg-surface, var(--bg-deep));
    box-shadow: none;
  }

  .edit-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 18px 24px 14px;
    border-bottom: 1px solid var(--border);
  }

  .edit-header h3 {
    font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif);
    font-size: 17px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 400px;
    margin: 0;
  }

  .edit-close {
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    display: flex;
    padding: 4px;
    border-radius: 2px;
    flex-shrink: 0;
    transition: color 140ms ease;
  }
  .edit-close:hover { color: var(--text-primary); }

  .edit-body {
    flex: 1;
    padding: 20px 24px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .edit-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .edit-field label {
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0.02em;
    color: var(--text-muted);
  }

  .edit-field textarea {
    background: transparent;
    color: var(--text-primary);
    border: 1px solid var(--border);
    border-radius: 2px;
    padding: 10px 12px;
    font-size: 14px;
    font-family: var(--v2-font-body, var(--font-ui));
    outline: none;
    resize: vertical;
    transition: border-color 140ms ease;
  }

  .edit-field textarea:focus { border-color: var(--text-primary); }

  .edit-field :global(.ui-input.mono) {
    font-family: var(--font-mono);
    font-size: 12px;
  }

  .edit-footer {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
    padding: 14px 24px;
    border-top: 1px solid var(--border);
  }

  .edit-footer :global(.ui-button) {
    border-radius: 2px;
    box-shadow: none;
  }

  .editorial-dossier {
    display: grid;
    grid-template-columns: clamp(7rem, 16vw, 12rem) minmax(0, 1fr);
    gap: 20px 36px;
    padding: clamp(28px, 4vw, 48px) 0;
    border-block: 1px solid var(--border);
    background: transparent;
  }
  .dossier-index { display: grid; align-content: start; gap: 6px; padding-top: 10px; border-top: 1px solid var(--text-primary); }
  .dossier-index strong { font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif); font-size: 15px; font-weight: 500; line-height: 1.3; color: var(--text-primary); }
  .editorial-dossier > .desc { max-width: 68ch; margin: 0; color: var(--text-secondary); font-size: 14.5px; line-height: 1.85; text-wrap: pretty; }
  .archive-facts { grid-column: 2; display: grid; grid-template-columns: repeat(auto-fit, minmax(9.5rem, 1fr)); gap: 0 24px; margin: 0; border-top: 1px solid var(--border); }
  .archive-facts div { min-width: 0; padding: 14px 0; border-bottom: 1px solid var(--border); }
  .archive-facts dt { color: var(--text-muted); font: 400 11.5px/1.2 var(--v2-font-body, var(--font-ui)); letter-spacing: 0.02em; }
  .archive-facts dd { margin: 6px 0 0; overflow: hidden; color: var(--text-primary); font-size: 13px; font-variant-numeric: tabular-nums; text-overflow: ellipsis; white-space: nowrap; }
  .private-review { grid-column: 1 / -1; margin: 12px 0 0; padding: 18px 24px; border-left: 1px solid var(--text-primary); background: transparent; }
  .private-review > span { color: var(--text-muted); font: 400 11.5px/1.2 var(--v2-font-body, var(--font-ui)); letter-spacing: 0.06em; }
  .private-review p { max-width: 72ch; margin: 10px 0; color: var(--text-primary); font-family: var(--v2-font-heading, "Shippori Mincho", "Noto Serif SC", "Songti SC", Georgia, serif); font-weight: 400; font-size: clamp(1.05rem, 1.5vw, 1.3rem); line-height: 1.75; }
  .private-review footer { color: var(--text-muted); font: 400 12px/1.2 var(--v2-font-body, var(--font-ui)); font-variant-numeric: tabular-nums; }
  @media(max-width:42rem){.editorial-dossier{grid-template-columns:1fr}.archive-facts{grid-column:1}.private-review{grid-column:1}}
  .mobile-companion-note { display: inline-flex; align-items: center; gap: 8px; min-height: 40px; padding: 0 14px; border: 1px solid var(--border); border-radius: 2px; color: var(--text-secondary); background: transparent; font-size: 13px; }

  /* ── Reduced motion：media query 与 data-motion 双信号降级 ── */
  @media (prefers-reduced-motion: reduce) {
    .bg-layer { animation: none; }
    .poster-frame,
    .shot,
    .shot img,
    .detail-fav-btn,
    .session-row,
    .achieve-bar i,
    .contact-grid img,
    .contact-grid :global(.cached-image) { transition: none; }
    .shot:hover img { transform: none; }
    .contact-grid figure:hover img,
    .contact-grid figure:hover :global(.cached-image) { opacity: 1; }
  }
  :global([data-motion="reduce"]) .bg-layer { animation: none; }
  :global([data-motion="reduce"]) .poster-frame,
  :global([data-motion="reduce"]) .shot,
  :global([data-motion="reduce"]) .shot img,
  :global([data-motion="reduce"]) .detail-fav-btn,
  :global([data-motion="reduce"]) .session-row,
  :global([data-motion="reduce"]) .achieve-bar i,
  :global([data-motion="reduce"]) .contact-grid img,
  :global([data-motion="reduce"]) .contact-grid :global(.cached-image) { transition: none; }
  :global([data-motion="reduce"]) .shot:hover img { transform: none; }
  :global([data-motion="reduce"]) .contact-grid figure:hover img,
  :global([data-motion="reduce"]) .contact-grid figure:hover :global(.cached-image) { opacity: 1; }
</style>
