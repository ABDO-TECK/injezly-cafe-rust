import { useRef, useState } from 'react';
import { Badge, Button, Select, useToast } from './iids';
import { useI18n } from '../lib/i18n';
import {
  BARISTA_AUDIO_ACCEPT,
  BARISTA_SOUND_PRESET_OPTIONS,
  MAX_BARISTA_SOUND_BYTES,
  playBaristaNotificationSound,
} from '../lib/baristaSound';

export interface BaristaSoundSettingsValue {
  barista_sound_preset: string;
  barista_custom_sound: string;
  barista_custom_sound_name: string;
}

export interface BaristaSoundSettingsSectionProps {
  preset: string;
  customSound: string;
  customSoundName: string;
  onChange: (next: BaristaSoundSettingsValue) => void;
  title?: string;
  subtitle?: string;
  selectLabel?: string;
}

export function BaristaSoundSettingsSection({
  preset,
  customSound,
  customSoundName,
  onChange,
  title,
  subtitle,
  selectLabel,
}: BaristaSoundSettingsSectionProps) {
  const { isAr, t } = useI18n();
  const { pushToast } = useToast();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [testing, setTesting] = useState(false);

  const hasCustom = customSound.trim().length > 0;
  const effectivePreset =
    preset === 'custom' && !hasCustom ? 'chime' : preset || 'chime';

  const presetOptions = BARISTA_SOUND_PRESET_OPTIONS.filter(
    (opt) => opt.value !== 'custom' || hasCustom,
  ).map((opt) => ({
    value: opt.value,
    label: isAr ? opt.label_ar : opt.label_en,
  }));

  async function handleTestSound() {
    setTesting(true);
    try {
      const ok = await playBaristaNotificationSound({
        preset: effectivePreset,
        customSound,
      });
      if (!ok) {
        pushToast(
          t('تعذر تشغيل الصوت في المتصفح الحالي', 'Could not play notification sound'),
          'warn',
        );
      }
    } finally {
      setTesting(false);
    }
  }

  function handleAudioFileSelected(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;

    if (file.size > MAX_BARISTA_SOUND_BYTES) {
      pushToast(
        t(
          'حجم الملف الصوتي يتجاوز الحد المسموح (1.5 ميجابايت)',
          'Audio file exceeds the 1.5 MB limit',
        ),
        'bad',
      );
      return;
    }

    const reader = new FileReader();
    reader.onload = () => {
      const result = typeof reader.result === 'string' ? reader.result : '';
      const lower = result.toLowerCase();
      if (
        !result ||
        (!lower.startsWith('data:audio/') && !lower.startsWith('data:video/webm;base64,'))
      ) {
        pushToast(
          t(
            'صيغة الملف غير مدعومة. الصيغ المدعومة: MP3, WAV, OGG, M4A, AAC, WEBM, FLAC',
            'Unsupported audio format. Use MP3, WAV, OGG, M4A, AAC, WEBM, or FLAC.',
          ),
          'bad',
        );
        return;
      }

      const probe = new Audio();
      const acceptAudio = () => {
        onChange({
          barista_sound_preset: 'custom',
          barista_custom_sound: result,
          barista_custom_sound_name: file.name,
        });
        pushToast(
          t(
            `تم تجهيز الصوت «${file.name}». اضغط حفظ الإعدادات لتفعيله لدى الباريستا.`,
            `Loaded "${file.name}". Click Save Settings to apply on Barista screen.`,
          ),
          'good',
        );
      };

      probe.onloadeddata = () => acceptAudio();
      probe.onerror = () => {
        if (probe.canPlayType(file.type || 'audio/mpeg') !== '') {
          acceptAudio();
        } else {
          pushToast(
            t(
              'تعذر قراءة الملف الصوتي في هذا المتصفح، جرّب صيغة MP3 أو WAV أو OGG',
              'Could not decode audio file; try MP3, WAV, or OGG',
            ),
            'bad',
          );
        }
      };
      probe.src = result;
      probe.load();
    };
    reader.readAsDataURL(file);
  }

  return (
    <div
      style={{
        display: 'grid',
        gap: 10,
        padding: 12,
        borderRadius: 10,
        border: '1px solid var(--ids-border)',
        background: 'var(--ids-raised)',
      }}
    >
      <div style={{ display: 'grid', gap: 4 }}>
        <strong style={{ fontSize: 13 }}>
          {title ?? t('صوت إشعارات شاشة الباريستا', 'Barista Notification Sound')}
        </strong>
        <span className="ids-muted" style={{ fontSize: 12 }}>
          {subtitle ??
            t(
              'اختر نغمة ضيافة مدمجة أو ارفع ملفك الصوتي الخاص بصيغ MP3 / WAV / OGG / M4A / AAC / WEBM / FLAC (حتى 1.5 ميجابايت).',
              'Choose a built-in chime or upload your own audio file (MP3, WAV, OGG, M4A, AAC, WEBM, FLAC up to 1.5 MB).',
            )}
        </span>
      </div>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'minmax(220px, 1fr) auto',
          gap: 10,
          alignItems: 'end',
        }}
      >
        <Select
          label={selectLabel ?? t('نغمة التنبيه عند وصول طلب جديد', 'Incoming Order Alert Tone')}
          value={effectivePreset}
          onChange={(e) =>
            onChange({
              barista_sound_preset: e.target.value,
              barista_custom_sound: customSound,
              barista_custom_sound_name: customSoundName,
            })
          }
          options={presetOptions}
        />

        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          <Button
            type="button"
            size="compact"
            variant="secondary"
            loading={testing}
            onClick={() => void handleTestSound()}
          >
            {t('🔊 تجربة الصوت', '🔊 Test Sound')}
          </Button>
          <Button
            type="button"
            size="compact"
            variant="secondary"
            onClick={() => fileInputRef.current?.click()}
          >
            {t('رفع ملف صوتي', 'Upload Audio')}
          </Button>
        </div>
      </div>

      <input
        ref={fileInputRef}
        type="file"
        accept={BARISTA_AUDIO_ACCEPT}
        style={{ display: 'none' }}
        onChange={handleAudioFileSelected}
      />

      {hasCustom && (
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            gap: 8,
            flexWrap: 'wrap',
          }}
        >
          <Badge tone={effectivePreset === 'custom' ? 'accent' : 'neutral'}>
            {t('الملف المرفوع:', 'Custom audio:')} {customSoundName || t('صوت مخصص', 'Custom clip')}
          </Badge>
          <Button
            type="button"
            size="compact"
            variant="ghost"
            onClick={() =>
              onChange({
                barista_sound_preset: effectivePreset === 'custom' ? 'chime' : effectivePreset,
                barista_custom_sound: '',
                barista_custom_sound_name: '',
              })
            }
          >
            {t('إزالة الصوت المخصص', 'Remove Custom Sound')}
          </Button>
        </div>
      )}
    </div>
  );
}
