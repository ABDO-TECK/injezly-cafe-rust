export type BaristaSoundPreset = 'chime' | 'bell' | 'soft' | 'urgent' | 'custom';

export const MAX_BARISTA_SOUND_BYTES = 1_500_000;
export const BARISTA_AUDIO_ACCEPT = '.mp3,.wav,.ogg,.m4a,.aac,.webm,.flac,audio/*';

export interface BaristaSoundPresetOption {
  value: BaristaSoundPreset;
  label_ar: string;
  label_en: string;
}

export const BARISTA_SOUND_PRESET_OPTIONS: BaristaSoundPresetOption[] = [
  { value: 'chime', label_ar: 'رنين ضيافة دافئ (الافتراضي)', label_en: 'Warm Hospitality Chime (Default)' },
  { value: 'bell', label_ar: 'جرس الكافيه الكلاسيكي', label_en: 'Classic Cafe Service Bell' },
  { value: 'soft', label_ar: 'تنبيه هادئ بنغمتين', label_en: 'Gentle Two-Note Tone' },
  { value: 'urgent', label_ar: 'تنبيه مزدوج واضح للضغط', label_en: 'Clear Double Chime' },
  { value: 'custom', label_ar: 'ملف صوتي مخصص', label_en: 'Custom Audio File' },
];

let sharedCustomAudioEl: HTMLAudioElement | null = null;

function playSynthesizedPreset(preset: BaristaSoundPreset): boolean {
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return false;
    const ctx = new AudioCtx();
    const now = ctx.currentTime + 0.01;

    const triggerTone = (
      freq: number,
      startOffset: number,
      duration: number,
      peakGain: number,
      type: OscillatorType = 'triangle',
      harmonicFreq?: number,
    ) => {
      const start = now + startOffset;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = type;
      osc.frequency.setValueAtTime(freq, start);

      gain.gain.setValueAtTime(0.0001, start);
      gain.gain.linearRampToValueAtTime(peakGain, start + 0.014);
      gain.gain.exponentialRampToValueAtTime(0.0008, start + duration);

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(start);
      osc.stop(start + duration + 0.02);

      if (harmonicFreq) {
        const harm = ctx.createOscillator();
        const hGain = ctx.createGain();
        harm.type = 'sine';
        harm.frequency.setValueAtTime(harmonicFreq, start);
        hGain.gain.setValueAtTime(0.0001, start);
        hGain.gain.linearRampToValueAtTime(peakGain * 0.45, start + 0.01);
        hGain.gain.exponentialRampToValueAtTime(0.0008, start + duration * 0.8);
        harm.connect(hGain);
        hGain.connect(ctx.destination);
        harm.start(start);
        harm.stop(start + duration + 0.02);
      }
    };

    if (preset === 'bell') {
      triggerTone(1046.5, 0, 0.85, 0.16, 'sine', 2093);
      triggerTone(1318.5, 0.02, 0.72, 0.09, 'triangle');
    } else if (preset === 'soft') {
      triggerTone(587.33, 0, 0.36, 0.11, 'sine');
      triggerTone(880.0, 0.12, 0.48, 0.12, 'sine', 1760);
    } else if (preset === 'urgent') {
      triggerTone(783.99, 0, 0.2, 0.15, 'triangle', 1567.98);
      triggerTone(1046.5, 0.11, 0.26, 0.16, 'sine', 2093);
      triggerTone(783.99, 0.34, 0.2, 0.15, 'triangle', 1567.98);
      triggerTone(1046.5, 0.45, 0.35, 0.17, 'sine', 2093);
    } else {
      // 'chime' (default): warm ascending hospitality chord (E5 - G#5 - B5 - E6)
      triggerTone(659.25, 0, 0.55, 0.12, 'triangle', 1318.51);
      triggerTone(830.61, 0.075, 0.55, 0.11, 'sine');
      triggerTone(987.77, 0.15, 0.62, 0.11, 'sine');
      triggerTone(1318.51, 0.225, 0.72, 0.13, 'triangle', 2637.02);
    }

    window.setTimeout(() => {
      void ctx.close().catch(() => {});
    }, 1400);
    return true;
  } catch {
    return false;
  }
}

export async function playBaristaNotificationSound(opts?: {
  preset?: string | null;
  customSound?: string | null;
}): Promise<boolean> {
  const presetRaw = (opts?.preset ?? 'chime').trim().toLowerCase();
  const customSound = opts?.customSound?.trim() ?? '';

  if (presetRaw === 'custom' && customSound.startsWith('data:')) {
    try {
      if (!sharedCustomAudioEl) {
        sharedCustomAudioEl = new Audio();
      }
      sharedCustomAudioEl.pause();
      sharedCustomAudioEl.currentTime = 0;
      sharedCustomAudioEl.src = customSound;
      sharedCustomAudioEl.volume = 0.9;
      await sharedCustomAudioEl.play();
      return true;
    } catch {
      return playSynthesizedPreset('chime');
    }
  }

  const preset: BaristaSoundPreset =
    presetRaw === 'bell' || presetRaw === 'soft' || presetRaw === 'urgent' ? presetRaw : 'chime';
  return playSynthesizedPreset(preset);
}
