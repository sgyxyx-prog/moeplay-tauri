<script lang="ts">
  import { animeStore } from '../../stores/anime.svelte';
  import { invokeCmd } from '../../api/core';
  import type { SearchItem, Road } from '../../stores/anime.svelte';
  import Icon from '../Icon.svelte';
  import { Button, EmptyState } from '../ui';
  import { AsyncState, Drawer } from '../ui-v2';
  import { focusRovingItem, nextRovingIndex } from './a11y';
  import { debugLog } from '../../utils/debug';
  import { rankSearchItems } from '../../utils/animeSource';
  import { platformStore } from '../../platform/runtime.svelte';

  const rules = $derived(animeStore.sortedRules);
  const detailName = $derived(animeStore.detailName);
  // nonce 门控：readyNonce 追上当前 nonce 才渲染，防止闪现上一部番的旧分集
  let readyNonce = $state(-1);
  const isOpen = $derived(
    animeStore.sourceSheetOpen &&
    animeStore.view !== 'player' &&
    animeStore.sourceSheetNonce === readyNonce
  );

  type SourceStatus = 'pending' | 'success' | 'error' | 'noResult' | 'unsupported' | 'captchaRequired' | 'verifying';
  type SourceResult = { items: SearchItem[]; status: SourceStatus; message?: string };

  // ── 第一步：搜索状态 (组件内部管理, 不污染 store) ──
  let searchQuery = $state('');
  let activeSearchKeyword = $state('');
  let searchResults = $state<Map<string, SourceResult>>(new Map());
  let activeRuleName = $state('');
  let onlyHits = $state(false);
  let searchToken = 0;

  // ── 第二步：选集状态 ──
  let step = $state<'search' | 'episodes'>('search');
  let episodeRoads = $state<Road[]>([]);
  let episodeRuleName = $state('');
  let episodeSourceUrl = $state('');
  let episodeItemName = $state('');
  let activeRoadIdx = $state(0);
  let episodeReversed = $state(false);
  let episodeFilter = $state('');
  let loadingRoads = $state(false);
  let loadError = $state<string | null>(null);
  let sourceTabRefs = $state<Array<HTMLButtonElement | null>>([]);
  let roadTabRefs = $state<Array<HTMLButtonElement | null>>([]);

  const SEASON_SUFFIX_RE = /\s*(?:第[一二三四五六七八九十\d]+[季部期]|Season\s*\d+|S\d+|Part\s*\d+).*$/i;

  const aliasChips = $derived.by(() => {
    const chips: string[] = [];
    const seen = new Set<string>();
    const add = (value: string | undefined) => {
      const clean = (value ?? '').trim();
      if (!clean || seen.has(clean.toLowerCase())) return;
      seen.add(clean.toLowerCase());
      chips.push(clean);
    };
    const stripped = detailName.replace(SEASON_SUFFIX_RE, '').trim();
    if (stripped && stripped !== detailName.trim()) add(stripped);
    const originalTitle = animeStore.detailSubject?.name;
    if (originalTitle && originalTitle.trim() !== detailName.trim()) add(originalTitle);
    if (detailName.trim() && chips.length > 0) add(detailName);
    return chips;
  });

  function classifySearchError(err: unknown): { status: SourceStatus; message: string } {
    const msg = err instanceof Error ? err.message : String(err ?? '');
    const unsupIdx = msg.indexOf('UNSUPPORTED_SEARCH:');
    if (unsupIdx >= 0) {
      return { status: 'unsupported', message: msg.slice(unsupIdx).replace(/^UNSUPPORTED_SEARCH:\s*/, '') || '该规则未配置搜索地址' };
    }
    const capIdx = msg.indexOf('CAPTCHA_REQUIRED:');
    if (capIdx >= 0 || msg.includes('需要验证') || msg.toLowerCase().includes('captcha')) {
      return { status: 'captchaRequired', message: (capIdx >= 0 ? msg.slice(capIdx) : msg).replace(/^CAPTCHA_REQUIRED:\s*/, '') || '需要源站验证' };
    }
    return { status: 'error', message: msg };
  }

  function statusRank(result: SourceResult | undefined): number {
    switch (result?.status ?? 'pending') {
      case 'success': return 0;
      case 'pending': return 1;
      case 'verifying': return 2;
      case 'captchaRequired': return 3;
      case 'noResult': return 4;
      case 'unsupported': return 5;
      case 'error': return 6;
      default: return 7;
    }
  }

  const summary = $derived.by(() => {
    let hits = 0;
    let pending = 0;
    let captcha = 0;
    let unsupported = 0;
    let failed = 0;
    for (const rule of rules) {
      const st = searchResults.get(rule.name)?.status ?? 'pending';
      if (st === 'success') hits += 1;
      else if (st === 'pending' || st === 'verifying') pending += 1;
      else if (st === 'captchaRequired') captcha += 1;
      else if (st === 'unsupported') unsupported += 1;
      else if (st === 'error') failed += 1;
    }
    return { hits, pending, captcha, unsupported, failed };
  });

  const sortedRules = $derived.by(() => {
    const ordered = [...rules].sort((a, b) => {
      const ra = searchResults.get(a.name);
      const rb = searchResults.get(b.name);
      const diff = statusRank(ra) - statusRank(rb);
      if (diff !== 0) return diff;
      if (ra?.status === 'success' && rb?.status === 'success') {
        return rb.items.length - ra.items.length;
      }
      return 0;
    });
    if (onlyHits && summary.hits > 0) {
      return ordered.filter((r) => searchResults.get(r.name)?.status === 'success');
    }
    return ordered;
  });

  const activeSourceIdx = $derived.by(() => {
    if (sortedRules.length === 0) return -1;
    const idx = sortedRules.findIndex((r) => r.name === activeRuleName);
    return idx >= 0 ? idx : 0;
  });

  // 每次「打开」面板用单调递增 nonce 触发一次搜索
  $effect(() => {
    const nonce = animeStore.sourceSheetNonce;
    const open = animeStore.sourceSheetOpen;
    const ruleCount = rules.length;
    if (open && nonce !== readyNonce && animeStore.detailName) {
      step = 'search';
      episodeRoads = [];
      episodeItemName = '';
      activeRoadIdx = 0;
      episodeReversed = false;
      episodeFilter = '';
      onlyHits = false;
      loadError = null;
      searchQuery = animeStore.detailName;
      activeSearchKeyword = animeStore.detailName;
      readyNonce = nonce;
      startSearch(animeStore.detailName);
    } else if (open && nonce === readyNonce && animeStore.detailName && ruleCount > 0 && searchResults.size === 0) {
      searchQuery = animeStore.detailName;
      activeSearchKeyword = animeStore.detailName;
      startSearch(animeStore.detailName);
    }
  });

  // 如果用户取消或无命中，自动关闭“只看命中”
  $effect(() => {
    if (onlyHits && summary.hits === 0 && summary.pending === 0) {
      onlyHits = false;
    }
  });

  function startSearch(keywordInput?: string) {
    const keyword = (keywordInput ?? searchQuery ?? detailName).trim();
    if (!keyword) return;
    if (rules.length === 0) {
      console.warn('[SourceSheet] startSearch bail:', { keyword, rulesLen: rules.length });
      return;
    }
    const token = ++searchToken;
    activeSearchKeyword = keyword;
    searchQuery = keyword;
    loadError = null;
    if (!activeRuleName || !rules.some((r) => r.name === activeRuleName)) {
      activeRuleName = rules[0].name;
    }
    const init = new Map<string, SourceResult>();
    for (const rule of rules) init.set(rule.name, { items: [], status: 'pending' });
    searchResults = init;
    debugLog(`[SourceSheet] searching "${keyword}" across ${rules.length} rules (token=${token})`);

    const targets = [...rules];
    let cursor = 0;
    const concurrency = Math.min(6, targets.length);
    const worker = async () => {
      while (cursor < targets.length) {
        if (token !== searchToken) return;
        const rule = targets[cursor++];
        const ruleName = rule.name;
        try {
          const items = await invokeCmd<SearchItem[]>('anime_search', { ruleName, keyword });
          debugLog(`[SourceSheet] ${ruleName}: ${items.length} results (token=${token}, current=${searchToken})`);
          if (token !== searchToken) return;
          const ok = items.length > 0;
          const next = new Map(searchResults);
          next.set(ruleName, { items: rankSearchItems(keyword, items), status: ok ? 'success' : 'noResult' });
          searchResults = next;
          if (ok) {
            const curOk = activeRuleName && next.get(activeRuleName)?.status === 'success';
            if (!curOk) activeRuleName = ruleName;
          }
        } catch (err) {
          console.error(`[SourceSheet] ${ruleName} FAILED (token=${token}, current=${searchToken}):`, err);
          if (token !== searchToken) return;
          const classified = classifySearchError(err);
          const next = new Map(searchResults);
          next.set(ruleName, { items: [], status: classified.status, message: classified.message });
          searchResults = next;
        }
      }
    };
    for (let i = 0; i < concurrency; i += 1) void worker();
  }

  function submitSearch(event: Event) {
    event.preventDefault();
    if (!searchQuery.trim()) return;
    startSearch(searchQuery.trim());
  }

  // 单源重试：只重新搜索指定的源，不动其它源
  function retrySource(ruleName: string) {
    const keyword = (activeSearchKeyword || detailName).trim();
    if (!keyword) return;
    const token = searchToken;
    const next = new Map(searchResults);
    next.set(ruleName, { items: [], status: 'pending' });
    searchResults = next;
    invokeCmd<SearchItem[]>('anime_search', { ruleName, keyword })
      .then((items) => {
        if (token !== searchToken) return;
        const ok = items.length > 0;
        const n = new Map(searchResults);
        n.set(ruleName, { items: rankSearchItems(keyword, items), status: ok ? 'success' : 'noResult' });
        searchResults = n;
      })
      .catch((err) => {
        if (token !== searchToken) return;
        const classified = classifySearchError(err);
        const n = new Map(searchResults);
        n.set(ruleName, { items: [], status: classified.status, message: classified.message });
        searchResults = n;
      });
  }

  function retryFailedSources() {
    for (const rule of rules) {
      const st = searchResults.get(rule.name)?.status;
      if (st === 'error' || st === 'captchaRequired') {
        retrySource(rule.name);
      }
    }
  }

  function verifySource(ruleName: string) {
    const keyword = (activeSearchKeyword || detailName).trim();
    if (!keyword) return;
    const next = new Map(searchResults);
    next.set(ruleName, { items: [], status: 'verifying', message: '验证窗口已打开' });
    searchResults = next;
    invokeCmd('anime_verify_rule_webview', { ruleName, keywordOrUrl: keyword, mode: 'search' })
      .then(() => {
        const n = new Map(searchResults);
        n.set(ruleName, { items: [], status: 'captchaRequired', message: '完成源站验证后，点击重试该源' });
        searchResults = n;
      })
      .catch((err) => {
        const n = new Map(searchResults);
        n.set(ruleName, { items: [], status: 'captchaRequired', message: String(err) || '验证窗口打开失败' });
        searchResults = n;
      });
  }

  async function onSelectResult(ruleName: string, item: SearchItem) {
    loadingRoads = true;
    loadError = null;
    episodeRuleName = ruleName;
    episodeSourceUrl = item.url;
    episodeItemName = item.name;
    try {
      const roads = await invokeCmd<Road[]>('anime_fetch_roads', {
        ruleName,
        pageUrl: item.url,
      });
      if (roads.length > 0) {
        episodeRoads = roads;
        activeRoadIdx = 0;
        episodeReversed = false;
        episodeFilter = '';
        step = 'episodes';
      } else {
        loadError = '未能解析到播放线路';
      }
    } catch (e) {
      loadError = sourceErrorMessage(e);
    } finally {
      loadingRoads = false;
    }
  }

  function sourceErrorMessage(error: unknown): string {
    const message = String(error ?? '').toLowerCase();
    if (message.includes('timeout') || message.includes('超时')) return '来源响应超时，请重试或切换其它来源';
    if (message.includes('captcha') || message.includes('验证')) return '来源需要完成验证后才能读取剧集';
    if (message.includes('network') || message.includes('连接') || message.includes('fetch')) return '来源暂时无法连接，请检查网络后重试';
    return '读取剧集失败，请重试或切换其它来源';
  }

  function playEpisodeFromSheet(epIdx: number) {
    animeStore.setRoadsForPlayback(episodeRoads, episodeRuleName, episodeSourceUrl);
    animeStore.sourceSheetOpen = false;
    animeStore.playEpisode(activeRoadIdx, epIdx);
  }

  function backToSearch() {
    step = 'search';
    loadError = null;
  }

  function closeSheet() {
    animeStore.sourceSheetOpen = false;
  }

  function getStatusColor(status: string): string {
    switch (status) {
      case 'success': return '#4ade80';
      case 'noResult': return '#fb923c';
      case 'unsupported': return '#94a3b8';
      case 'captchaRequired': return '#facc15';
      case 'verifying': return '#60a5fa';
      case 'error': return '#f87171';
      default: return '#6b7280';
    }
  }

  function selectSource(index: number) {
    const target = sortedRules[index];
    if (!target) return;
    activeRuleName = target.name;
    focusRovingItem(sourceTabRefs, index);
  }

  function handleSourceKeydown(event: KeyboardEvent, index: number) {
    const next = nextRovingIndex(event.key, index, sortedRules.length, 'vertical');
    if (next === null) return;
    event.preventDefault();
    selectSource(next);
  }

  function selectRoad(index: number) {
    activeRoadIdx = index;
    focusRovingItem(roadTabRefs, index);
  }

  function handleRoadKeydown(event: KeyboardEvent, index: number) {
    const next = nextRovingIndex(event.key, index, episodeRoads.length, 'horizontal');
    if (next === null) return;
    event.preventDefault();
    selectRoad(next);
  }

  // 当前源的搜索结果
  const currentSource = $derived(activeSourceIdx >= 0 ? sortedRules[activeSourceIdx] : undefined);
  const currentResult = $derived(currentSource ? searchResults.get(currentSource.name) : undefined);
  // 当前线路的分集
  const currentEpisodes = $derived(episodeRoads[activeRoadIdx]?.episodes ?? []);
  const visibleEpisodeEntries = $derived.by(() => {
    const q = episodeFilter.trim().toLowerCase();
    const mapped = currentEpisodes.map((ep, idx) => ({ ep, idx }));
    const filtered = q
      ? mapped.filter(({ ep, idx }) => (ep.name || `第${idx + 1}集`).toLowerCase().includes(q) || String(idx + 1).includes(q))
      : mapped;
    return episodeReversed ? [...filtered].reverse() : filtered;
  });
  // 历史记录：上次看到的集数
  const historyEntry = $derived(animeStore.history.find((h) => h.name === detailName));
  const lastWatchedEp = $derived(historyEntry?.lastEpisode ?? -1);
  const lastWatchedEpName = $derived(
    lastWatchedEp >= 0 && lastWatchedEp < currentEpisodes.length
      ? (currentEpisodes[lastWatchedEp]?.name || `第${lastWatchedEp + 1}集`)
      : '',
  );
</script>

{#snippet sheetActions()}
  {#if step === 'episodes'}
    <button class="source-back" type="button" onclick={backToSearch}>
      <Icon name="chevronLeft" size={18} />返回选源
    </button>
  {/if}
{/snippet}

<Drawer
  open={isOpen}
  title={step === 'episodes' ? (episodeItemName || '选择剧集') : '选择播放源'}
  description={step === 'episodes' ? '选择线路与剧集；关闭播放器后会回到当前剧集。' : `正在为“${activeSearchKeyword || detailName}”检查可用经典来源。`}
  actions={sheetActions}
  side={platformStore.isAndroid ? "right" : "bottom"}
  size="lg"
  density={platformStore.isAndroid ? "couch" : "comfortable"}
  onClose={closeSheet}
  initialFocus={step === 'episodes' ? `[data-episode-key="${activeRoadIdx}-${Math.max(lastWatchedEp, 0)}"]` : '[data-source-tab]'}
  returnFocus
  class="anime-source-drawer"
>
  <div class="source-sheet">
    {#if step === 'episodes'}
      <!-- ── 第二步：线路 + 分集选择 ── -->
      <div class="episode-view">
        <div class="episode-toolbar">
          {#if episodeRoads.length > 1}
            <div class="road-tabs" role="tablist" aria-label="播放线路">
              {#each episodeRoads as road, i}
                <button
                  bind:this={roadTabRefs[i]}
                  type="button"
                  role="tab"
                  class="road-tab"
                  class:active={activeRoadIdx === i}
                  aria-selected={activeRoadIdx === i}
                  tabindex={activeRoadIdx === i ? 0 : -1}
                  onclick={() => selectRoad(i)}
                  onkeydown={(event) => handleRoadKeydown(event, i)}
                >{road.name || `线路${i + 1}`}</button>
              {/each}
            </div>
          {/if}
          <div class="episode-tools">
            {#if lastWatchedEp >= 0 && lastWatchedEp < currentEpisodes.length}
              <button
                type="button"
                class="ep-tool-pill is-accent"
                onclick={() => playEpisodeFromSheet(lastWatchedEp)}
              >续播 · {lastWatchedEpName}</button>
            {/if}
            {#if currentEpisodes.length > 20}
              <label class="ep-filter-input">
                <Icon name="search" size={13} />
                <input type="search" bind:value={episodeFilter} placeholder="筛选集数…" aria-label="筛选剧集" />
              </label>
            {/if}
            {#if currentEpisodes.length > 1}
              <button
                type="button"
                class="ep-tool-pill"
                onclick={() => (episodeReversed = !episodeReversed)}
              >{episodeReversed ? '倒序' : '正序'}</button>
            {/if}
          </div>
        </div>

        <div class="episode-scroll">
          {#if currentEpisodes.length === 0}
            <EmptyState icon="film" title="该线路暂无剧集" class="source-empty" />
          {:else if visibleEpisodeEntries.length === 0}
            <EmptyState icon="search" title={`未找到匹配“${episodeFilter}”的剧集`} class="source-empty" />
          {:else}
            <div class="episode-grid">
              {#each visibleEpisodeEntries as { ep, idx } (ep.url + idx)}
                <button
                  class="episode-btn"
                  type="button"
                  data-episode-key={`${activeRoadIdx}-${idx}`}
                  aria-current={idx === lastWatchedEp ? "step" : undefined}
                  class:watched={idx <= lastWatchedEp}
                  class:last-watched={idx === lastWatchedEp}
                  onclick={() => playEpisodeFromSheet(idx)}
                  title={ep.name}
                >
                  {ep.name || `第${idx + 1}集`}
                  {#if idx === lastWatchedEp}
                    <span class="ep-badge">续</span>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    {:else}
      <!-- ── 第一步：可编辑搜索栏 + 汇总筛选 + 选源 ── -->
      <div class="source-search-head">
        <form class="source-search-form" aria-label="调整选源搜索词" onsubmit={submitSearch}>
          <label class="source-search-field">
            <Icon name="search" size={14} />
            <input
              type="search"
              bind:value={searchQuery}
              placeholder="输入番名或别名重新检索…"
              aria-label="选源搜索词"
            />
          </label>
          <Button type="submit" variant="primary" size="sm" disabled={!searchQuery.trim()}>重新搜索</Button>
        </form>
        {#if aliasChips.length > 0}
          <div class="alias-chips" aria-label="标题别名快捷搜索">
            {#each aliasChips as chip (chip)}
              <button
                type="button"
                class="alias-chip"
                class:active={activeSearchKeyword === chip}
                onclick={() => startSearch(chip)}
              >{chip}</button>
            {/each}
          </div>
        {/if}
        {#if rules.length > 0}
          <div class="source-summary-bar" role="status">
            <div class="summary-stats">
              <span class="stat-ok">{summary.hits} 命中</span>
              {#if summary.pending > 0}<span>· {summary.pending} 检索中</span>{/if}
              {#if summary.captcha > 0}<span class="stat-warn">· {summary.captcha} 需验证</span>{/if}
              {#if summary.unsupported > 0}<span>· {summary.unsupported} 无搜索</span>{/if}
              {#if summary.failed > 0}<span class="stat-err">· {summary.failed} 失败</span>{/if}
            </div>
            <div class="summary-actions">
              <button
                type="button"
                class="summary-pill"
                class:active={onlyHits}
                disabled={summary.hits === 0}
                onclick={() => (onlyHits = !onlyHits)}
              >只看命中</button>
              {#if summary.failed > 0 || summary.captcha > 0}
                <button type="button" class="summary-pill" onclick={retryFailedSources}>重试失败源</button>
              {/if}
            </div>
          </div>
        {/if}
      </div>

      <div class="source-body">
        <div class="source-tabs" role="tablist" aria-label="经典播放来源" aria-orientation="vertical">
          {#each sortedRules as rule, i (rule.name)}
            {@const result = searchResults.get(rule.name)}
            {@const status = result?.status ?? 'pending'}
            <button
              bind:this={sourceTabRefs[i]}
              class="source-tab"
              class:active={activeSourceIdx === i}
              type="button"
              role="tab"
              data-source-tab={i === 0 ? "" : undefined}
              aria-selected={activeSourceIdx === i}
              aria-controls="anime-source-results"
              tabindex={activeSourceIdx === i ? 0 : -1}
              onclick={() => selectSource(i)}
              onkeydown={(event) => handleSourceKeydown(event, i)}
            >
              <span class="source-dot" style="background: {getStatusColor(status)}"></span>
              <span class="source-name">{rule.name}</span>
              {#if result?.items.length}
                <span class="source-count">{result.items.length}</span>
              {/if}
            </button>
          {/each}
        </div>

        <!-- Result list -->
        <div class="source-results" id="anime-source-results" role="tabpanel">
          {#if loadingRoads}
            <AsyncState state="loading" title="正在读取线路" description="来源已匹配，正在获取可播放剧集。" compact loadingDelayMs={0} />
          {:else if rules.length === 0}
            <EmptyState
              icon="settings"
              title="还没有可用播放源"
              description="规则正在恢复，或尚未安装任何来源。关闭面板后到规则页安装来源。"
              class="source-empty"
            />
          {:else if !currentResult || currentResult.status === 'pending'}
            <AsyncState state="loading" title="正在检索来源" description="可先切换其他来源查看已返回结果。" compact loadingDelayMs={0} />
          {:else if currentResult.status === 'verifying'}
            <AsyncState state="refreshing" title="等待源站验证" description={currentResult.message || "验证完成后可重试当前来源。"} compact />
          {:else if currentResult.status === 'unsupported'}
            <EmptyState
              icon="info"
              title="该规则未配置搜索地址"
              description={currentResult.message || '此来源暂不支持关键词搜索，可切换其他来源。'}
              class="source-empty"
            />
          {:else if currentResult.status === 'captchaRequired'}
            <EmptyState
              icon="shield"
              title="该源需要验证"
              description={currentResult.message || '完成验证后可只重试该源'}
              action={{ label: '验证并重试', onclick: () => currentSource && verifySource(currentSource.name) }}
              class="source-empty"
            />
            <div class="captcha-actions">
              <Button variant="quiet" press={() => currentSource && retrySource(currentSource.name)}>重试该源</Button>
            </div>
          {:else if currentResult.status === 'error'}
            <EmptyState
              icon="x"
              title="检索失败"
              description={currentResult.message || undefined}
              action={{ label: '重试', onclick: () => currentSource && retrySource(currentSource.name) }}
              class="source-empty"
            />
          {:else if currentResult.status === 'noResult' || currentResult.items.length === 0}
            <EmptyState
              icon="search"
              title={`该源未找到「${activeSearchKeyword || detailName}」`}
              action={{ label: '重试该源', onclick: () => currentSource && retrySource(currentSource.name) }}
              class="source-empty"
            />
          {:else}
            <div class="result-list">
              {#each currentResult.items as item (item.url)}
                <Button variant="quiet" fullWidth class="result-item" press={() => currentSource && onSelectResult(currentSource.name, item)}>
                  <Icon name="film" size={16} />
                  <span class="result-name" title={item.name}>{item.name}</span>
                  <Icon name="chevronRight" size={14} />
                </Button>
              {/each}
            </div>
          {/if}

          {#if loadError}
            <div class="load-error">{loadError}</div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</Drawer>

<style>
  :global(.v2-drawer.anime-source-drawer) { width: min(64rem, calc(100vw - 1rem)); max-height: min(84vh, 56rem); }
  :global(.v2-drawer.anime-source-drawer .v2-drawer__body) { padding: 0; }
  @media (orientation: landscape) and (max-width: 900px) {
    :global(.v2-drawer--right.anime-source-drawer) {
      top: 0;
      right: 0;
      bottom: 0;
      left: auto;
      width: min(390px, 86vw);
      min-width: 300px;
      max-height: none;
      border-radius: 0;
    }
    :global(.v2-drawer--right.anime-source-drawer .v2-drawer__header) { padding: 10px 14px; }
    :global(.v2-drawer--right.anime-source-drawer .v2-drawer__heading h2) { font-size: 1.05rem; }
    :global(.v2-drawer--right.anime-source-drawer .v2-drawer__heading p) { font-size: .72rem; }
    :global(.v2-drawer--right.anime-source-drawer .source-sheet) { height: 100%; }
    .source-tabs { width: 116px; }
    .source-tab { padding-inline: 10px; font-size: 12px; }
    .episode-scroll { padding-inline: 12px; }
    .episode-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
    .episode-btn { min-height: 44px; padding-inline: 5px; font-size: 12px; }
  }
  .source-back {
    min-height: 2.3rem;
    display: inline-flex;
    align-items: center;
    gap: .35rem;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.12));
    border-radius: .55rem;
    background: transparent;
    color: var(--text-primary, #f2f4f8);
    padding: .4rem .7rem;
    cursor: pointer;
  }
  .source-sheet {
    position: fixed;
    bottom: 0;
    left: 50%;
    transform: translateX(-50%);
    width: min(680px, 92vw);
    height: min(640px, 82vh);
    background: var(--bg-surface, #11151f);
    border-radius: 16px 16px 0 0;
    z-index: 41;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    animation: slide-up 0.24s ease;
    box-shadow: 0 -10px 36px rgba(0, 0, 0, 0.55);
  }
  .source-search-head {
    display: grid;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.08));
    background: var(--bg-elev, #161b27);
    flex-shrink: 0;
  }
  .source-search-form { display: flex; align-items: center; gap: 8px; }
  .source-search-field {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 11px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.1));
    border-radius: 8px;
    background: var(--bg-deep, #0b0e14);
    color: var(--text-muted, #6b7488);
  }
  .source-search-field:focus-within { border-color: var(--accent, #e8557f); }
  .source-search-field input {
    width: 100%;
    height: 34px;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text-primary, #f2f4f8);
    font: inherit;
    font-size: 13px;
  }
  .alias-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .alias-chip {
    padding: 3px 9px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.1));
    border-radius: 999px;
    background: transparent;
    color: var(--text-secondary, #aeb6c6);
    font-size: 11.5px;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease, color 140ms ease;
  }
  .alias-chip.active, .alias-chip:hover {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--text-primary, #f2f4f8);
  }
  .source-summary-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 12px;
    color: var(--text-secondary, #aeb6c6);
  }
  .summary-stats, .summary-actions { display: flex; align-items: center; gap: 7px; flex-wrap: wrap; }
  .stat-ok { color: #4ade80; font-weight: 600; }
  .stat-warn { color: #facc15; }
  .stat-err { color: #f87171; }
  .summary-pill {
    padding: 3px 9px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.14));
    border-radius: 999px;
    background: transparent;
    color: var(--text-secondary, #aeb6c6);
    font-size: 11.5px;
    cursor: pointer;
  }
  .summary-pill.active {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 18%, transparent);
    color: var(--text-primary, #f2f4f8);
  }
  .summary-pill:disabled { opacity: 0.4; cursor: not-allowed; }

  .source-body { display: flex; flex: 1; min-height: 0; }
  .source-tabs {
    width: 184px;
    flex-shrink: 0;
    overflow-y: auto;
    border-right: 1px solid var(--border, rgba(255, 255, 255, 0.08));
    padding: 8px 0;
    background: color-mix(in srgb, var(--bg-deep, #0b0e14) 50%, transparent);
  }
  .source-tab {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 10px 14px;
    border: none;
    border-right: 2px solid transparent;
    background: transparent;
    color: var(--text-secondary, #aeb6c6);
    font-size: 13px;
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease, border-color 140ms ease;
    text-align: left;
  }
  .source-tab:hover { background: rgba(255, 255, 255, 0.05); color: var(--text-primary, #f2f4f8); }
  .source-tab.active {
    background: color-mix(in srgb, var(--accent, #e8557f) 12%, transparent);
    color: var(--text-primary, #f2f4f8);
    border-right-color: var(--accent, #e8557f);
  }
  .source-dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
  .source-name { flex: 1; min-width: 0; overflow-wrap: anywhere; line-height: 1.3; }
  .source-count {
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(74, 222, 128, 0.14);
    color: #4ade80;
    font: 700 10.5px/1.4 var(--font-mono, monospace);
  }
  .source-results { flex: 1; overflow-y: auto; padding: 10px 0; min-width: 0; }
  :global(.ui-empty.source-empty) {
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    gap: 10px; padding: 40px 20px; color: var(--text-muted, #6b7488); font-size: 13px;
  }
  :global(.ui-empty.source-empty p) { margin: 0; }
  .captcha-actions { display: flex; justify-content: center; padding: 0 20px 24px; }
  .result-list { display: flex; flex-direction: column; gap: 3px; padding: 0 10px; }
  :global(.ui-button.result-item) {
    display: flex; align-items: center; gap: 10px; padding: 12px 14px;
    border: 1px solid transparent; border-radius: 8px; background: transparent;
    color: var(--text-secondary, #aeb6c6); font-size: 13.5px; cursor: pointer;
    transition: background 140ms ease, color 140ms ease, border-color 140ms ease; text-align: left; width: 100%;
  }
  :global(.ui-button.result-item:hover) {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 35%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 10%, transparent);
    color: var(--text-primary, #f2f4f8);
  }
  .result-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .load-error { text-align: center; padding: 12px; color: #f87171; font-size: 12px; }

  /* ── 第二步：选集 ── */
  .episode-view { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .episode-toolbar {
    display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap;
    padding: 12px 16px 8px; border-bottom: 1px solid var(--border, rgba(255, 255, 255, 0.08)); flex-shrink: 0;
  }
  .road-tabs { display: flex; gap: 7px; flex-wrap: wrap; }
  .road-tab {
    min-height: 2.2rem; padding: .35rem .8rem;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.1)); border-radius: .6rem;
    background: rgba(255, 255, 255, .03); color: var(--text-secondary, #aeb6c6); cursor: pointer;
  }
  .road-tab.active {
    color: #fff;
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 16%, transparent);
  }
  .episode-tools { display: flex; align-items: center; gap: 7px; flex-wrap: wrap; }
  .ep-filter-input {
    display: flex; align-items: center; gap: 5px; padding: 0 9px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.12)); border-radius: 7px;
    background: var(--bg-deep, #0b0e14); color: var(--text-muted, #6b7488);
  }
  .ep-filter-input input { width: 108px; height: 28px; border: 0; outline: 0; background: transparent; color: var(--text-primary, #f2f4f8); font: inherit; font-size: 12px; }
  .ep-tool-pill {
    min-height: 30px; padding: 0 11px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.14)); border-radius: 999px;
    background: transparent; color: var(--text-secondary, #aeb6c6); font-size: 12px; cursor: pointer;
  }
  .ep-tool-pill.is-accent {
    border-color: var(--accent, #e8557f);
    background: var(--accent, #e8557f);
    color: #fff;
    font-weight: 600;
  }
  .episode-scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 12px 16px 16px; }
  .episode-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 8px; }
  .episode-btn {
    position: relative; padding: 11px 8px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.08)); border-radius: 10px;
    background: rgba(255, 255, 255, 0.03); color: var(--text-secondary, #aeb6c6);
    font-size: 13px; font-weight: 500; cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease, color 140ms ease, transform 140ms ease;
    text-align: center; overflow: visible; text-overflow: ellipsis; white-space: nowrap;
  }
  .episode-btn:hover {
    border-color: color-mix(in srgb, var(--accent, #e8557f) 60%, transparent);
    background: color-mix(in srgb, var(--accent, #e8557f) 12%, transparent);
    color: #fff; transform: translateY(-1px);
  }
  .episode-btn.watched { color: var(--text-muted, #6b7488); border-color: rgba(255, 255, 255, 0.05); }
  .episode-btn.last-watched {
    border-color: var(--accent, #e8557f);
    background: color-mix(in srgb, var(--accent, #e8557f) 14%, transparent);
    color: var(--accent, #e8557f);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent, #e8557f) 24%, transparent);
  }
  .ep-badge {
    position: absolute; top: -5px; right: -5px;
    font-size: 9px; font-weight: 700;
    background: var(--accent, #e8557f); color: #fff;
    padding: 1px 5px; border-radius: 6px; line-height: 1.25;
  }
  @keyframes slide-up { from { transform: translate(-50%, 100%); } to { transform: translate(-50%, 0); } }
  :global(.v2-drawer.anime-source-drawer) .source-sheet {
    position: static; width: 100%; height: min(70vh, 46rem); transform: none;
    border-radius: 0; box-shadow: none; animation: none; z-index: auto;
  }
  @media (prefers-reduced-motion: reduce) {
    .source-sheet, .source-sheet * { animation: none !important; transition: none !important; }
    .episode-btn:hover { transform: none; }
  }
  :global([data-motion="reduce"]) .source-sheet,
  :global([data-motion="reduce"]) .source-sheet * { animation: none !important; transition: none !important; }
</style>
