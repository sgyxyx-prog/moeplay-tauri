<script lang="ts">
  import { onMount } from "svelte";
  import Switch from "../ui/Switch.svelte";
  import { uiStore } from "../../stores/ui.svelte";
  import {
    formatGamepadBattery,
    getCombinedGamepads,
    getNativeGamepadDiagnostics,
    readGamepadRumbleEnabled,
    readNativeGamepadBackgroundMode,
    setNativeGamepadBackgroundMode,
    subscribeNativeGamepads,
    triggerGamepadRumble,
    writeGamepadRumbleEnabled,
    type NativeGamepadDiagnostics,
    type NativeGamepadSnapshot,
  } from "../../actions/a11y/nativeGamepad";

  interface Props {
    onPadsChanged?: () => void;
  }

  let { onPadsChanged }: Props = $props();

  type LivePadTelemetry = {
    id: string;
    backend: string;
    battery: string;
    pressedButtons: string[];
    lx: number;
    ly: number;
    rx: number;
    ry: number;
  };

  const TESTER_BUTTON_LABELS: readonly string[] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Start", "L3", "R3", "↑", "↓", "←", "→", "Guide",
  ];

  let diag = $state<NativeGamepadDiagnostics>(getNativeGamepadDiagnostics());
  let allowBgInput = $state<boolean>(readNativeGamepadBackgroundMode());
  let rumbleEnabled = $state<boolean>(readGamepadRumbleEnabled());
  let livePads = $state<LivePadTelemetry[]>([]);

  function backendLabel(raw: string | undefined): string {
    switch (raw) {
      case "xinput": return "XInput";
      case "wgi-gamepad": return "WGI";
      case "wgi-raw": return "HID/WGI";
      case "winmm": return "WinMM";
      default: return "Web";
    }
  }

  function refresh() {
    diag = getNativeGamepadDiagnostics();
    const combined = getCombinedGamepads();
    livePads = combined.map((pad) => {
      const snap = pad as Partial<NativeGamepadSnapshot>;
      const pressedButtons: string[] = [];
      const count = Math.min(pad.buttons?.length ?? 0, TESTER_BUTTON_LABELS.length);
      for (let i = 0; i < count; i += 1) {
        const b = pad.buttons[i];
        if (b && (b.pressed || (b.value ?? 0) >= 0.5)) {
          pressedButtons.push(TESTER_BUTTON_LABELS[i]);
        }
      }
      return {
        id: pad.id ?? "",
        backend: backendLabel(snap.backend),
        battery: formatGamepadBattery(snap.batteryLevel),
        pressedButtons,
        lx: Number((pad.axes?.[0] ?? 0).toFixed(2)),
        ly: Number((pad.axes?.[1] ?? 0).toFixed(2)),
        rx: Number((pad.axes?.[2] ?? 0).toFixed(2)),
        ry: Number((pad.axes?.[3] ?? 0).toFixed(2)),
      };
    });
  }

  async function toggleBackgroundInput(on: boolean) {
    allowBgInput = on;
    await setNativeGamepadBackgroundMode(on);
    refresh();
    onPadsChanged?.();
    uiStore.notify(
      on ? "已开启串流/浮窗兼容模式（有游戏运行时会自动暂停防串台）" : "已关闭串流/浮窗兼容模式，仅前台窗口响应手柄",
      "success",
    );
  }

  function toggleRumble(on: boolean) {
    rumbleEnabled = on;
    writeGamepadRumbleEnabled(on);
    if (on) triggerGamepadRumble(0.35, 65);
    uiStore.notify(on ? "已开启手柄触觉微震动反馈" : "已关闭手柄震动反馈", "success");
  }

  onMount(() => {
    refresh();
    const timer = setInterval(refresh, 100);
    const release = subscribeNativeGamepads(() => {
      refresh();
      onPadsChanged?.();
    });
    return () => {
      clearInterval(timer);
      release();
    };
  });
</script>

<div class="s-row">
  <div class="s-info">
    <span class="s-label">串流 / 浮窗兼容模式</span>
    <span class="s-desc">兼容 UU 远程悬浮窗或第三方浮层抢占窗口焦点导致手柄无反应；有游戏运行时自动暂停防串台</span>
  </div>
  <Switch checked={allowBgInput} onchange={(e) => void toggleBackgroundInput((e.target as HTMLInputElement).checked)} />
</div>

<div class="s-row">
  <div class="s-info">
    <span class="s-label">手柄触觉微震动反馈</span>
    <span class="s-desc">移动焦点或确认启动时给予轻量震动反馈（支持 XInput 硬件马达与浏览器震动接口）</span>
  </div>
  <Switch checked={rumbleEnabled} onchange={(e) => toggleRumble((e.target as HTMLInputElement).checked)} />
</div>

<div class="s-pad-diag" data-testid="gamepad-diagnostics">
  <div class="s-pad-diag__head">
    <strong>实时手柄诊断与按键测试</strong>
    <span class="s-pad-diag__meta">
      {diag.available
        ? `原生多后端 (${diag.backends.join(" / ") || "XInput"})`
        : "浏览器 Web Gamepad"}
      · {diag.foreground === false ? "窗口未在焦点" : "输入通道就绪"}
    </span>
  </div>
  {#if livePads.length === 0}
    <p class="s-pad-diag__empty">未检测到已连接手柄；接入手柄或按任意按键即可在此实时看到按键、电量与摇杆反馈。按 Guide / Home 键可从后台唤起萌游。</p>
  {:else}
    {#each livePads as pad, idx (pad.id + idx)}
      <div class="s-pad-diag__device">
        <div class="s-pad-diag__title">
          <em>{pad.backend}</em>
          {#if pad.battery}<em class="battery">{pad.battery}</em>{/if}
          <span>{pad.id || ("手柄 #" + (idx + 1))}</span>
        </div>
        <div class="s-pad-diag__live">
          <span class="s-pad-diag__axes">L({pad.lx.toFixed(2)}, {pad.ly.toFixed(2)}) · R({pad.rx.toFixed(2)}, {pad.ry.toFixed(2)})</span>
          <div class="s-pad-diag__btns">
            {#if pad.pressedButtons.length > 0}
              {#each pad.pressedButtons as btnLabel}
                <kbd class="s-pad-diag__btn active">{btnLabel}</kbd>
              {/each}
            {:else}
              <span class="s-pad-diag__idle">按任意按键或拨动摇杆测试…</span>
            {/if}
          </div>
        </div>
      </div>
    {/each}
  {/if}
</div>

<style>
  .s-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 14px 0;
    border-bottom: 1px solid var(--border);
  }
  .s-info { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .s-label { font-size: 13.5px; font-weight: 500; color: var(--text-primary); }
  .s-desc { font-size: 12px; color: var(--text-muted); line-height: 1.45; }
  .s-pad-diag {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    margin: 6px 0 10px;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: color-mix(in srgb, var(--bg-card) 75%, transparent);
  }
  .s-pad-diag__head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .s-pad-diag__head strong { font-size: 12.5px; font-weight: 600; color: var(--text-primary); }
  .s-pad-diag__meta { font: 500 11px var(--font-mono); color: var(--text-muted); }
  .s-pad-diag__empty { margin: 0; font-size: 12px; color: var(--text-muted); line-height: 1.5; }
  .s-pad-diag__device { display: flex; flex-direction: column; gap: 6px; padding-top: 8px; border-top: 1px solid var(--border); }
  .s-pad-diag__title { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .s-pad-diag__title em { flex: 0 0 auto; padding: 1px 6px; border-radius: 2px; background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--text-primary); font: 600 10px var(--font-mono); font-style: normal; }
  .s-pad-diag__title em.battery { background: rgba(121, 230, 167, 0.16); color: #9ff0bf; }
  .s-pad-diag__title span { overflow: hidden; font-size: 12px; color: var(--text-secondary); text-overflow: ellipsis; white-space: nowrap; }
  .s-pad-diag__live { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .s-pad-diag__axes { font: 500 11px var(--font-mono); color: var(--text-muted); }
  .s-pad-diag__btns { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .s-pad-diag__btn.active { padding: 2px 8px; border: 1px solid var(--accent); border-radius: 2px; background: color-mix(in srgb, var(--accent) 26%, transparent); color: var(--text-primary); font: 700 11px var(--font-mono); }
  .s-pad-diag__idle { font-size: 11.5px; color: var(--text-dim); }
</style>
