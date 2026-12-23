/**
 * Lightweight native Canvas 2D matte darkroom ambient stage.
 * Replaces the heavy three/WebGL scene while keeping KineticSceneContract.
 * Renders calm gradients tinted by --v2-accent/palette with zero particles,
 * and stops on a single static frame when prefers-reduced-motion is active.
 */

import { createKineticMotionDriver, KineticMotionDriver } from "../motionDriver";
import { parseCssColorToRgb } from "../palette";
import { recommendedRenderDpr } from "../quality";
import type {
  KineticPalette,
  KineticQuality,
  KineticRgb,
  KineticSceneContract,
  KineticSceneOptions,
} from "../types";

const ALPHA: Record<KineticQuality, number> = { high: 1, medium: 0.85, low: 0.68 };

const cByte = (v: number) => Math.max(0, Math.min(255, Math.round(v * 255)));
const rgba = (c: KineticRgb, a: number) => `rgba(${cByte(c.r)},${cByte(c.g)},${cByte(c.b)},${a.toFixed(4)})`;
const mix = (a: KineticRgb, b: KineticRgb, t: number): KineticRgb => ({
  r: a.r + (b.r - a.r) * t,
  g: a.g + (b.g - a.g) * t,
  b: a.b + (b.b - a.b) * t,
});

function isReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof document === "undefined") return false;
  return (
    document.documentElement.dataset.motion === "reduce" ||
    Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches)
  );
}

function readV2Accent(): KineticRgb | null {
  if (typeof window === "undefined" || typeof document === "undefined") return null;
  try {
    return parseCssColorToRgb(getComputedStyle(document.documentElement).getPropertyValue("--v2-accent").trim());
  } catch {
    return null;
  }
}

export class KineticScene implements KineticSceneContract {
  private quality: KineticQuality;
  private palette: KineticPalette;
  private v2Accent: KineticRgb | null = null;
  private readonly onFrame?: (deltaMs: number) => void;
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private driver: KineticMotionDriver | null = null;
  private resizeObserver: ResizeObserver | null = null;
  private motionQuery: MediaQueryList | null = null;
  private width = 1;
  private height = 1;
  private paused = false;
  private reduced = false;
  private mounted = false;

  constructor(options: KineticSceneOptions) {
    this.quality = options.quality;
    this.palette = options.palette;
    this.onFrame = options.onFrame;
  }

  async mount(canvas: HTMLCanvasElement): Promise<void> {
    this.dispose();
    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) throw new Error("Canvas 2D context is unavailable");

    this.canvas = canvas;
    this.ctx = ctx;
    this.v2Accent = readV2Accent();
    this.reduced = isReducedMotion();
    this.paused = false;

    const rect = canvas.getBoundingClientRect();
    const hostDpr = typeof window === "undefined" ? 1 : window.devicePixelRatio || 1;
    this.resize(rect.width || canvas.clientWidth || 1, rect.height || canvas.clientHeight || 1, hostDpr);

    if (typeof ResizeObserver === "function") {
      this.resizeObserver = new ResizeObserver(([entry]) => {
        if (!entry) return;
        this.resize(
          entry.contentRect.width,
          entry.contentRect.height,
          typeof window === "undefined" ? 1 : window.devicePixelRatio || 1,
        );
      });
      this.resizeObserver.observe(canvas);
    }
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      this.motionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
      this.motionQuery.addEventListener?.("change", this.handleMotionChange);
    }

    this.driver = createKineticMotionDriver();
    this.mounted = true;
    this.render(typeof performance === "undefined" ? 0 : performance.now());
    if (!this.reduced) this.driver.start(this.tick);
  }

  setPalette(palette: KineticPalette): void {
    this.palette = palette;
    this.v2Accent = readV2Accent();
    this.render(typeof performance === "undefined" ? 0 : performance.now());
  }

  setQuality(quality: KineticQuality): void {
    if (quality === this.quality) return;
    this.quality = quality;
    this.resize(this.width, this.height, typeof window === "undefined" ? 1 : window.devicePixelRatio || 1);
  }

  resize(width: number, height: number, dpr: number): void {
    if (!this.canvas || !this.ctx) return;
    this.width = Math.max(1, width);
    this.height = Math.max(1, height);
    const scale = recommendedRenderDpr(this.quality, dpr);
    const bw = Math.max(1, Math.round(this.width * scale));
    const bh = Math.max(1, Math.round(this.height * scale));
    if (this.canvas.width !== bw) this.canvas.width = bw;
    if (this.canvas.height !== bh) this.canvas.height = bh;
    this.ctx.setTransform(scale, 0, 0, scale, 0, 0);
    this.render(typeof performance === "undefined" ? 0 : performance.now());
  }

  pause(): void {
    this.paused = true;
    this.driver?.pause();
  }

  resume(): void {
    this.paused = false;
    if (this.mounted && !this.reduced) this.driver?.resume();
  }

  dispose(): void {
    this.mounted = false;
    this.driver?.dispose();
    this.driver = null;
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    this.motionQuery?.removeEventListener?.("change", this.handleMotionChange);
    this.motionQuery = null;
    this.canvas = null;
    this.ctx = null;
    this.paused = false;
  }

  private readonly handleMotionChange = (): void => {
    this.reduced = isReducedMotion();
    if (this.reduced) {
      this.driver?.pause();
      this.render(0);
    } else if (this.mounted && !this.paused) {
      this.driver?.start(this.tick);
    }
  };

  private readonly tick = (time: number, delta: number): void => {
    if (!this.ctx || this.paused) return;
    this.onFrame?.(delta);
    this.render(time);
  };

  private render(timeMs: number): void {
    const ctx = this.ctx;
    if (!ctx) return;
    const w = this.width;
    const h = this.height;
    const t = this.reduced ? 0 : timeMs * 0.00012;
    const k = ALPHA[this.quality];
    const { bg, surface, accent, glow } = this.palette;
    const warm = mix(surface, this.v2Accent ?? accent, 0.32);

    ctx.fillStyle = rgba(bg, 1);
    ctx.fillRect(0, 0, w, h);

    const wash = ctx.createRadialGradient(
      w * (0.28 + 0.08 * Math.sin(t * 0.9)),
      h * (0.22 + 0.06 * Math.cos(t * 0.7)),
      0,
      w * 0.28,
      h * 0.22,
      Math.max(w, h) * 0.9,
    );
    wash.addColorStop(0, rgba(surface, 0.42 * k));
    wash.addColorStop(0.55, rgba(surface, 0.16 * k));
    wash.addColorStop(1, rgba(bg, 0));
    ctx.fillStyle = wash;
    ctx.fillRect(0, 0, w, h);

    const ax = w * (0.72 + 0.09 * Math.cos(t * 0.65 + 1.4));
    const ay = h * (0.36 + 0.08 * Math.sin(t * 0.52 + 0.8));
    const ambient = ctx.createRadialGradient(ax, ay, 0, ax, ay, Math.max(w, h) * 0.72);
    ambient.addColorStop(0, rgba(warm, 0.2 * k));
    ambient.addColorStop(0.5, rgba(warm, 0.06 * k));
    ambient.addColorStop(1, rgba(bg, 0));
    ctx.fillStyle = ambient;
    ctx.fillRect(0, 0, w, h);

    if (this.quality !== "low") {
      const sheen = mix(surface, glow, 0.18);
      const shift = 0.06 * Math.sin(t * 0.8 + 2.2);
      const band = ctx.createLinearGradient(0, h * (0.1 + shift), w, h * (0.82 - shift));
      band.addColorStop(0, rgba(sheen, 0));
      band.addColorStop(0.48, rgba(sheen, 0.08 * k));
      band.addColorStop(1, rgba(sheen, 0));
      ctx.fillStyle = band;
      ctx.fillRect(0, 0, w, h);
    }

    const outer = Math.hypot(w * 0.5, h * 0.5);
    const vignette = ctx.createRadialGradient(w * 0.5, h * 0.5, outer * 0.35, w * 0.5, h * 0.5, outer);
    vignette.addColorStop(0, rgba(bg, 0));
    vignette.addColorStop(1, rgba(bg, 0.45));
    ctx.fillStyle = vignette;
    ctx.fillRect(0, 0, w, h);
  }
}

export function createKineticScene(options: KineticSceneOptions): KineticScene {
  return new KineticScene(options);
}
