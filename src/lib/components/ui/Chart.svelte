<script lang="ts" module>
  let chartRegistered = false;
</script>

<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  // chart.js 体积较大：仅在本组件挂载时按需动态加载已使用的图元，避免进入主入口 chunk。
  import type { ChartData, ChartOptions, ChartType } from "chart.js";

  let {
    type,
    data,
    options,
  }: {
    type: ChartType;
    data: ChartData;
    options?: ChartOptions;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let chart = $state<import("chart.js").Chart | null>(null);
  let destroyed = false;

  onMount(async () => {
    if (!canvas) return;
    const {
      Chart: ChartJS,
      BarController,
      BarElement,
      LineController,
      LineElement,
      PointElement,
      DoughnutController,
      ArcElement,
      CategoryScale,
      LinearScale,
      Tooltip,
      Legend,
      Filler,
    } = await import("chart.js");
    if (destroyed || !canvas) return;
    if (!chartRegistered) {
      ChartJS.register(
        BarController,
        BarElement,
        LineController,
        LineElement,
        PointElement,
        DoughnutController,
        ArcElement,
        CategoryScale,
        LinearScale,
        Tooltip,
        Legend,
        Filler,
      );
      chartRegistered = true;
    }
    chart = new ChartJS(canvas, { type, data, options });
  });

  $effect(() => {
    if (!chart) return;
    chart.data = data;
    if (options) chart.options = options;
    chart.update("none");
  });

  onDestroy(() => {
    destroyed = true;
    chart?.destroy();
    chart = null;
  });
</script>

<div class="chart-wrap">
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .chart-wrap {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
