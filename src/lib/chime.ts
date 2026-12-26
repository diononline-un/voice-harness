/**
 * Synthesizes gentle, pleasant "elevator-ding" audio cues via the Web Audio API
 * for recording start and stop—zero external audio files or native deps needed.
 */

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === "undefined") return null;
  const Ctx =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext })
      .webkitAudioContext;
  if (!Ctx) return null;
  if (!sharedAudioCtx || sharedAudioCtx.state === "closed") {
    sharedAudioCtx = new Ctx();
  }
  if (sharedAudioCtx.state === "suspended") {
    void sharedAudioCtx.resume().catch(() => {});
  }
  return sharedAudioCtx;
}

function playBellNote(
  ctx: AudioContext,
  freqHz: number,
  startOffsetSec: number,
  durationSec: number,
  peakGain: number
): void {
  const now = ctx.currentTime + startOffsetSec;
  const osc = ctx.createOscillator();
  const overtone = ctx.createOscillator();
  const gain = ctx.createGain();
  const overtoneGain = ctx.createGain();

  osc.type = "sine";
  osc.frequency.setValueAtTime(freqHz, now);

  // Soft 2x harmonic gives a warm glass/elevator chime timbre.
  overtone.type = "sine";
  overtone.frequency.setValueAtTime(freqHz * 2, now);

  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(peakGain, now + 0.015);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + durationSec);

  overtoneGain.gain.setValueAtTime(0.0001, now);
  overtoneGain.gain.exponentialRampToValueAtTime(peakGain * 0.22, now + 0.012);
  overtoneGain.gain.exponentialRampToValueAtTime(0.0001, now + durationSec * 0.65);

  osc.connect(gain);
  overtone.connect(overtoneGain);
  overtoneGain.connect(gain);
  gain.connect(ctx.destination);

  osc.start(now);
  overtone.start(now);
  osc.stop(now + durationSec + 0.02);
  overtone.stop(now + durationSec + 0.02);
}

/** Warm ascending two-tone elevator ding (E5 -> B5) when recording starts. */
export function playRecordStartChime(): void {
  try {
    const ctx = getAudioContext();
    if (!ctx) return;
    playBellNote(ctx, 659.25, 0, 0.34, 0.14);
    playBellNote(ctx, 987.77, 0.11, 0.48, 0.12);
  } catch {
    // Non-fatal in headless / muted environments.
  }
}

/** Soft descending resolving chime (A5 -> E5) when recording stops. */
export function playRecordStopChime(): void {
  try {
    const ctx = getAudioContext();
    if (!ctx) return;
    playBellNote(ctx, 880.0, 0, 0.26, 0.11);
    playBellNote(ctx, 659.25, 0.1, 0.4, 0.1);
  } catch {
    // Non-fatal in headless / muted environments.
  }
}
