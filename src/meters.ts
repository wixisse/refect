import { batch, cleanup, effect, signal } from "nsh";
import { Session } from "refect-native";
import { shown } from "./window";

export interface StageMeters {
  /** Dynamics compressor gain reduction in dB, >= 0. */
  reductionDb: number;
  /** Recent gain reduction in dB, oldest to newest. */
  reductionHistory: number[];
  /** Low-frequency energy as a linear full-scale fraction, 0..1. */
  bass: number;
  /** Raw low-frequency spectrum bars, 0..1 (about 20-200 Hz). */
  spectrum: number[];
  /** Stereo side share of output energy, 0..1. */
  width: number;
  /** Left-minus-right output energy balance, -1..1. */
  balance: number;
  /** Output headroom in dB; negative means clipping. */
  headroom: number;
  /** Current 8D or Quad orbit position in -1..1, or null outside those modes. */
  orbit: { x: number; z: number } | null;
}

const HISTORY = 24;
let reductionHistory: number[] = [];

export const stageMeters = signal<StageMeters>({ reductionDb: 0, reductionHistory: [], bass: 0, spectrum: [], width: 0, balance: 0, headroom: 60, orbit: null });

/** Samples the light-weight stage meters while the equalizer is on screen. */
export function watchStageMeters() {
  effect(() => {
    if (!shown()) return;
    let live = true;
    const sample = () => {
      if (!live) return;
      const readGr = (Session as { gainReduction?: () => number }).gainReduction;
      const readWidth = (Session as { stereoWidth?: () => number }).stereoWidth;
      const readBalance = (Session as { panBalance?: () => number }).panBalance;
      const readHeadroom = (Session as { headroom?: () => number }).headroom;
      const readSpectrum = (Session as { spectrum?: () => number[] }).spectrum;
      const readOrbit = (Session as { orbit?: () => number[] }).orbit;
      const levels = readSpectrum ? readSpectrum() : [];
      const spectrum = levels.slice(0, 8).map((level) => (Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0));
      let bass = 0;
      if (spectrum.length) {
        // Bars are 0..1 over a -54..0 dB scale; average their linear power.
        const power = spectrum.reduce((sum, level) => {
          const db = level * 54 - 54;
          return sum + 10 ** (db / 10);
        }, 0) / spectrum.length;
        bass = Math.min(1, Math.sqrt(power));
      }
      const reductionDb = readGr ? Math.max(0, readGr()) : 0;
      const width = readWidth ? Math.min(1, Math.max(0, readWidth())) : 0;
      const balance = readBalance ? Math.min(1, Math.max(-1, readBalance())) : 0;
      const headroom = readHeadroom ? readHeadroom() : 60;
      const rawOrbit = readOrbit ? readOrbit() : [];
      const orbit =
        Array.isArray(rawOrbit) && rawOrbit.length >= 2 && Number.isFinite(rawOrbit[0]) && Number.isFinite(rawOrbit[1])
          ? { x: Math.max(-1, Math.min(1, rawOrbit[0])), z: Math.max(-1, Math.min(1, rawOrbit[1])) }
          : null;
      reductionHistory = [...reductionHistory, reductionDb].slice(-HISTORY);
      batch(() => stageMeters.set({ reductionDb, reductionHistory, bass, spectrum, width, balance, headroom, orbit }));
    };
    queueMicrotask(() => live && sample());
    const timer = setInterval(sample, 33);
    cleanup(() => {
      live = false;
      clearInterval(timer);
    });
  });
}
