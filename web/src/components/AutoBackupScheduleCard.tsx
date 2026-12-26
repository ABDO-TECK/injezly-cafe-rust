import { useCallback, useEffect, useState, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  Input,
  Select,
  Surface,
  Switch,
  useToast,
} from './iids';
import {
  apiClient,
  ApiError,
  type AutoBackupSchedulePayload,
} from '../lib/api';
import { useI18n } from '../lib/i18n';

export interface AutoBackupScheduleCardProps {
  onBackupCreated?: () => void;
}

export function AutoBackupScheduleCard({ onBackupCreated }: AutoBackupScheduleCardProps) {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [schedule, setSchedule] = useState<AutoBackupSchedulePayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [running, setRunning] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const data = await apiClient.getBackupSchedule();
      setSchedule(data);
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تحميل جدول النسخ التلقائي', 'Failed to load backup schedule'),
        'bad',
      );
    } finally {
      setLoading(false);
    }
  }, [pushToast, t]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleSave(e: FormEvent) {
    e.preventDefault();
    if (!schedule) return;
    setSaving(true);
    try {
      const updated = await apiClient.updateBackupSchedule(schedule);
      setSchedule(updated);
      pushToast(t('تم حفظ إعدادات النسخ الاحتياطي التلقائي', 'Auto-backup schedule saved'), 'good');
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر حفظ الجدول', 'Failed saving schedule'),
        'bad',
      );
    } finally {
      setSaving(false);
    }
  }

  async function handleRunNow() {
    setRunning(true);
    try {
      const rec = await apiClient.runBackupNowShared();
      pushToast(
        t(`تم إنشاء نسخة احتياطية مشفّرة: ${rec.filename}`, `Encrypted backup created: ${rec.filename}`),
        'good',
      );
      onBackupCreated?.();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إنشاء النسخة الاحتياطية', 'Backup failed'),
        'bad',
      );
    } finally {
      setRunning(false);
    }
  }

  return (
    <Surface
      title={t('النسخ الاحتياطي التلقائي المجدول', 'Automated Encrypted Backups')}
      subtitle={t(
        'تشغيل أو إيقاف النسخ الاحتياطي التلقائي وتحديد التكرار والوقت وعدد النسخ المحتفظ بها',
        'Enable or disable automatic backups and choose frequency, time, and retention count',
      )}
      action={
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          {schedule && (
            <Badge tone={schedule.enabled ? 'good' : 'neutral'}>
              {schedule.enabled ? t('مفعّل', 'Active') : t('متوقف', 'Disabled')}
            </Badge>
          )}
          <Button
            type="button"
            size="compact"
            variant="secondary"
            icon="shield"
            loading={running}
            onClick={() => void handleRunNow()}
          >
            {t('إنشاء نسخة الآن', 'Backup Now')}
          </Button>
          <Button
            type="submit"
            form="auto-backup-schedule-form"
            size="compact"
            variant="primary"
            loading={saving}
            disabled={loading || !schedule}
          >
            {t('حفظ الجدول', 'Save Schedule')}
          </Button>
        </div>
      }
    >
      {loading || !schedule ? (
        <Alert tone="info">{t('جاري تحميل إعدادات النسخ التلقائي...', 'Loading schedule...')}</Alert>
      ) : (
        <form id="auto-backup-schedule-form" className="own-form-grid" onSubmit={(e) => void handleSave(e)}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12 }}>
            <Switch
              checked={schedule.enabled}
              label={t('تفعيل النسخ الاحتياطي التلقائي', 'Enable Automated Backups')}
              onChange={(v) => setSchedule({ ...schedule, enabled: v })}
            />
            {schedule.last_run_at && (
              <span className="ids-muted" style={{ fontSize: 12 }}>
                {t('آخر تشغيل:', 'Last run:')}{' '}
                <strong dir="ltr">{new Date(schedule.last_run_at).toLocaleString()}</strong>
              </span>
            )}
          </div>

          {schedule.last_error && (
            <Alert tone="bad" title={t('خطأ في آخر نسخة تلقائية', 'Last auto-backup error')}>
              {schedule.last_error}
            </Alert>
          )}

          <div className="own-form-2">
            <Select
              label={t('التكرار', 'Frequency')}
              value={schedule.frequency}
              onChange={(e) =>
                setSchedule({
                  ...schedule,
                  frequency: e.target.value as AutoBackupSchedulePayload['frequency'],
                })
              }
              options={[
                { value: 'daily', label: t('يومياً', 'Daily') },
                { value: 'every_6h', label: t('كل 6 ساعات', 'Every 6 hours') },
                { value: 'every_12h', label: t('كل 12 ساعة', 'Every 12 hours') },
                { value: 'weekly', label: t('أسبوعياً', 'Weekly') },
              ]}
            />
            <Input
              label={t('وقت التشغيل (HH:MM)', 'Scheduled Time (HH:MM)')}
              type="time"
              required
              dir="ltr"
              value={schedule.backup_time}
              onChange={(e) => setSchedule({ ...schedule, backup_time: e.target.value })}
            />
          </div>

          <div className="own-form-2">
            {schedule.frequency === 'weekly' ? (
              <Select
                label={t('يوم الأسبوع', 'Day of Week')}
                value={String(schedule.weekday)}
                onChange={(e) => setSchedule({ ...schedule, weekday: Number(e.target.value) })}
                options={[
                  { value: '0', label: t('الأحد', 'Sunday') },
                  { value: '1', label: t('الإثنين', 'Monday') },
                  { value: '2', label: t('الثلاثاء', 'Tuesday') },
                  { value: '3', label: t('الأربعاء', 'Wednesday') },
                  { value: '4', label: t('الخميس', 'Thursday') },
                  { value: '5', label: t('الجمعة', 'Friday') },
                  { value: '6', label: t('السبت', 'Saturday') },
                ]}
              />
            ) : (
              <div />
            )}
            <Input
              label={t('عدد النسخ التلقائية المحتفظ بها (1–90)', 'Retention Count (1–90)')}
              type="number"
              min={1}
              max={90}
              required
              value={String(schedule.retention_count)}
              onChange={(e) =>
                setSchedule({
                  ...schedule,
                  retention_count: Math.max(1, Math.min(90, Number(e.target.value) || 14)),
                })
              }
            />
          </div>
        </form>
      )}
    </Surface>
  );
}
