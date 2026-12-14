import { useCallback, useEffect, useState, type ChangeEvent, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  Input,
  StatCard,
  Surface,
  Switch,
  useToast,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type StagedUpdatePayload,
  type TransferMode,
  type UpdateChannel,
  type UpdateCheckPayload,
  type UpdateConfigPayload,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function transferModeBadge(
  mode: TransferMode,
  t: (ar: string, en: string) => string,
): { label: string; tone: 'good' | 'info' | 'warn' | 'accent' } {
  switch (mode) {
    case 'binary_delta':
      return { label: t('تحديث ثنائي تفاضلي (Binary Delta)', 'BINARY DELTA'), tone: 'good' };
    case 'app_file_diff':
      return { label: t('تحديث الملفات المتغيرة فقط (File Diff)', 'APP FILE DIFF'), tone: 'info' };
    case 'full_setup':
      return { label: t('المُثبّت الشامل الكامل (Full Setup)', 'FULL SETUP'), tone: 'warn' };
    default:
      return { label: t('مُحدَّث', 'UP TO DATE'), tone: 'accent' };
  }
}

export function UpdatesWorkspaceView() {
  const { t } = useI18n();
  const { pushToast } = useToast();

  const [config, setConfig] = useState<UpdateConfigPayload | null>(null);
  const [checkResult, setCheckResult] = useState<UpdateCheckPayload | null>(null);
  const [staged, setStaged] = useState<StagedUpdatePayload | null>(null);

  const [loading, setLoading] = useState(true);
  const [checking, setChecking] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [applying, setApplying] = useState(false);
  const [savingConfig, setSavingConfig] = useState(false);
  const [uploadingLocal, setUploadingLocal] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [applyingNotice, setApplyingNotice] = useState<string | null>(null);

  const [channel, setChannel] = useState<UpdateChannel>('beta');
  const [githubRepo, setGithubRepo] = useState('ABDO-TECK/injezly-cafe-rust');
  const [customFeedUrl, setCustomFeedUrl] = useState('');
  const [githubToken, setGithubToken] = useState('');
  const [autoCheck, setAutoCheck] = useState(true);
  const [localTargetVer, setLocalTargetVer] = useState('');
  const [showAdvancedSource, setShowAdvancedSource] = useState(false);

  const loadConfig = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const cfg = await apiClient.getUpdateConfig();
      setConfig(cfg);
      setStaged(cfg.staged);
      setChannel(cfg.channel);
      setGithubRepo(cfg.github_repo);
      setCustomFeedUrl(cfg.custom_feed_url);
      setAutoCheck(cfg.auto_check);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : t('تعذر تحميل إعدادات التحديث', 'Failed loading update config'));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    void loadConfig();
  }, [loadConfig]);

  useRealtimeReload(
    (ev) => ev.event === 'updater_updated',
    () => {
      void loadConfig();
    },
    150,
  );

  async function handleCheck(overrideChannel?: UpdateChannel) {
    const activeCh = overrideChannel ?? channel;
    setChecking(true);
    setError(null);
    try {
      const res = await apiClient.checkUpdates(activeCh);
      setCheckResult(res);
      if (res.update_available) {
        pushToast(
          t(
            `يتوفر إصدار جديد ${res.latest_version} (${formatBytes(res.download_size)})`,
            `Update ${res.latest_version} available (${formatBytes(res.download_size)})`,
          ),
          'good',
        );
      } else {
        pushToast(t('أنت تعمل على أحدث إصدار متاح لهذه القناة', 'Already on the latest release for this channel'), 'info');
      }
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('فشل التحقق من التحديثات', 'Update check failed');
      setError(msg);
      pushToast(msg, 'bad');
    } finally {
      setChecking(false);
    }
  }

  async function handleSwitchChannel(nextChannel: UpdateChannel, checkAfter = true) {
    setSavingConfig(true);
    setError(null);
    try {
      const updated = await apiClient.saveUpdateConfig({ channel: nextChannel });
      setConfig(updated);
      setChannel(updated.channel);
      pushToast(
        t(
          `تم التبديل إلى قناة ${nextChannel === 'stable' ? 'الإصدار المستقر (Stable)' : 'الإصدار التجريبي (Beta)'}`,
          `Switched to ${nextChannel.toUpperCase()} channel`,
        ),
        'good',
      );
      if (checkAfter) {
        await handleCheck(nextChannel);
      }
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('فشل تغيير القناة', 'Channel switch failed');
      setError(msg);
      pushToast(msg, 'bad');
    } finally {
      setSavingConfig(false);
    }
  }

  async function handleSaveSettings(e: FormEvent) {
    e.preventDefault();
    setSavingConfig(true);
    setError(null);
    try {
      const payload = {
        channel,
        github_repo: githubRepo,
        custom_feed_url: customFeedUrl,
        auto_check: autoCheck,
        ...(githubToken.trim() ? { github_token: githubToken.trim() } : {}),
      };
      const updated = await apiClient.saveUpdateConfig(payload);
      setConfig(updated);
      setGithubToken('');
      pushToast(t('تم حفظ إعدادات التحديثات بنجاح', 'Update feed settings saved'), 'good');
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('فشل حفظ الإعدادات', 'Failed saving settings');
      setError(msg);
      pushToast(msg, 'bad');
    } finally {
      setSavingConfig(false);
    }
  }

  async function handleClearToken() {
    setSavingConfig(true);
    try {
      const updated = await apiClient.saveUpdateConfig({ github_token: '' });
      setConfig(updated);
      pushToast(t('تم مسح رمز الوصول المحفوظ', 'Stored access token cleared'), 'info');
    } finally {
      setSavingConfig(false);
    }
  }

  async function handleDownloadAndStage() {
    setDownloading(true);
    setError(null);
    try {
      const res = await apiClient.downloadUpdate(channel);
      setStaged(res);
      pushToast(
        t(
          `تم تحميل والتحقق من ${res.reconstructed_files} ملف للإصدار ${res.target_version}`,
          `Downloaded and SHA-256 verified ${res.reconstructed_files} file(s) for ${res.target_version}`,
        ),
        'good',
      );
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('فشل تحميل أو تجهيز التحديث', 'Failed downloading update');
      setError(msg);
      pushToast(msg, 'bad');
    } finally {
      setDownloading(false);
    }
  }

  async function handleLocalPatchSelect(e: ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setUploadingLocal(true);
    setError(null);
    try {
      const res = await apiClient.stageLocalUpdate(file, localTargetVer || undefined);
      setStaged(res);
      pushToast(
        t(
          `تم استيراد حزمة التحديث المحلية (${res.reconstructed_files} ملف جاهز للتطبيق)`,
          `Imported offline update package (${res.reconstructed_files} file(s) staged)`,
        ),
        'good',
      );
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('فشل استيراد الحزمة المحلية', 'Offline package import failed');
      setError(msg);
      pushToast(msg, 'bad');
    } finally {
      setUploadingLocal(false);
    }
  }

  async function handleApplyAndRestart() {
    setApplying(true);
    setError(null);
    try {
      const res = await apiClient.applyUpdate();
      setApplyingNotice(
        t(
          `جاري إغلاق التطبيق وتطبيق التحديث إلى ${res.target_version} ثم إعادة التشغيل تلقائياً...`,
          `Shutting down cleanly, patching to ${res.target_version}, and restarting automatically...`,
        ),
      );
      pushToast(
        t('بدأ تطبيق التحديث وإعادة تشغيل النظام', 'Applying update and restarting'),
        'good',
      );
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : t('تعذر إطلاق أداة تطبيق التحديث', 'Failed launching updater');
      setError(msg);
      pushToast(msg, 'bad');
      setApplying(false);
    }
  }

  const modeInfo = checkResult
    ? transferModeBadge(checkResult.transfer_mode, t)
    : transferModeBadge('none', t);

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div>
          <div className="ids-eyebrow">{t('نظام التحديثات التفاضلي الذكي', 'DIFFERENTIAL BINARY AUTO-UPDATER')}</div>
          <h1>{t('التحديثات وإدارة القنوات', 'System Updates & Channels')}</h1>
          <p>
            {t(
              'يتم تحميل التعديلات الثنائية المتغيرة فقط (Binary Delta) مع التحقق الرقمي SHA-256 ونقطة استعادة تلقائية.',
              'Downloads only binary delta patches or changed files with SHA-256 verification and automatic rollback protection.',
            )}
          </p>
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <Badge tone={channel === 'stable' ? 'good' : 'warn'} mono>
            {channel.toUpperCase()}
          </Badge>
          <Button
            variant="primary"
            icon="refresh"
            loading={checking}
            disabled={loading || savingConfig}
            onClick={() => void handleCheck()}
          >
            {t('فحص التحديثات الآن', 'Check for Updates')}
          </Button>
        </div>
      </div>

      {error && (
        <Alert tone="bad" title={t('ملاحظة في التحديث', 'Update Notice')}>
          {error}
        </Alert>
      )}

      {applyingNotice && (
        <Alert tone="info" title={t('جاري تطبيق التحديث', 'Applying Update')}>
          {applyingNotice}
        </Alert>
      )}

      {checkResult?.stable_migration_available && (
        <Alert
          tone="good"
          title={t(
            `الإصدار المستقر (${checkResult.latest_stable_version}) متاح للانتقال الآن`,
            `Production Stable (${checkResult.latest_stable_version}) Ready`,
          )}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
            <span>
              {t(
                'تم إطلاق نسخة Stable مستقرة أحدث من نسختك التجريبية. يمكنك الانتقال إلى قناة المستقر بضغطة واحدة.',
                'A production Stable release is ready. Switch cleanly from Beta to the Stable channel with one click.',
              )}
            </span>
            <Button
              variant="primary"
              size="compact"
              loading={savingConfig}
              onClick={() => void handleSwitchChannel('stable', true)}
            >
              {t(`الترقية إلى المستقر ${checkResult.latest_stable_version}`, `Switch & Update to Stable`)}
            </Button>
          </div>
        </Alert>
      )}

      <div className="ids-stat-grid">
        <StatCard
          label={t('الإصدار المثبت حالياً', 'Current Installed Version')}
          value={<span className="ids-num">{config?.current_version ?? '—'}</span>}
          hint={t('النواة المحلية + الواجهة', 'Desktop + API Runtime')}
          icon="key"
          tone="accent"
        />
        <StatCard
          label={t('قناة التحديثات النشطة', 'Active Release Channel')}
          value={channel === 'stable' ? t('المستقر (Stable)', 'Stable') : t('التجريبي (Beta)', 'Beta')}
          hint={
            config?.last_checked_at
              ? t(`آخر فحص: ${new Date(config.last_checked_at).toLocaleString()}`, `Last checked: ${new Date(config.last_checked_at).toLocaleString()}`)
              : t('لم يتم الفحص بعد', 'Not checked yet')
          }
          icon="shield"
          tone={channel === 'stable' ? 'good' : 'warn'}
        />
        <StatCard
          label={t('حجم التحميل المتوقع', 'Payload Size')}
          value={
            checkResult?.update_available
              ? formatBytes(checkResult.download_size)
              : t('لا يوجد', 'None')
          }
          hint={
            checkResult?.update_available && checkResult.savings_percent > 0
              ? t(
                  `توفير ${checkResult.savings_percent}% مقارنة بالمثبت الكامل (${formatBytes(checkResult.full_setup_size)})`,
                  `Saves ${checkResult.savings_percent}% vs full setup (${formatBytes(checkResult.full_setup_size)})`,
                )
              : t('يتم إرسال الفروقات المتغيرة فقط', 'Delta-only transfer')
          }
          icon="download"
          tone="info"
        />
        <StatCard
          label={t('حالة التحديث المجهز', 'Staged Package')}
          value={
            staged
              ? <span className="ids-num">{staged.target_version}</span>
              : t('لا يوجد', 'None')
          }
          hint={
            staged
              ? t(`${staged.reconstructed_files} ملف جاهز للتطبيق`, `${staged.reconstructed_files} file(s) verified & staged`)
              : t('حمّل تحديثاً أو استورد حزمة محلية', 'Download or import a patch')
          }
          icon="check"
          tone={staged ? 'good' : undefined}
        />
      </div>

      <div className="ids-grid-2">
        <Surface
          title={t('حالة التحديث والقناة', 'Channel & Available Release')}
          subtitle={t('اختر قناة الاستلام وقم بتحميل الفروقات فقط', 'Choose your release track and fetch binary deltas')}
          action={
            <div style={{ display: 'flex', gap: 6 }}>
              <Button
                variant={channel === 'beta' ? 'primary' : 'secondary'}
                size="compact"
                disabled={savingConfig || checking}
                onClick={() => void handleSwitchChannel('beta', true)}
              >
                Beta
              </Button>
              <Button
                variant={channel === 'stable' ? 'primary' : 'secondary'}
                size="compact"
                disabled={savingConfig || checking}
                onClick={() => void handleSwitchChannel('stable', true)}
              >
                Stable
              </Button>
            </div>
          }
        >
          {staged && (
            <Alert tone="good" title={t(`تحديث جاهز للتطبيق (${staged.target_version})`, `Ready to Apply (${staged.target_version})`)}>
              <div style={{ display: 'grid', gap: 10 }}>
                <div>
                  {t(
                    `تم تجهيز ${staged.reconstructed_files} ملف متغير والتحقق من بصمتها الرقمية (حذف ${staged.deleted_files} ملف قديم). سيتم أخذ نسخة تراجع تلقائية قبل التبديل.`,
                    `${staged.reconstructed_files} changed file(s) SHA-256 verified (${staged.deleted_files} obsolete removal(s)). An automatic rollback snapshot will be saved.`,
                  )}
                </div>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <Button
                    variant="primary"
                    icon="refresh"
                    loading={applying}
                    onClick={() => void handleApplyAndRestart()}
                  >
                    {t('تطبيق التحديث وإعادة التشغيل الآن', 'Apply Update & Restart')}
                  </Button>
                </div>
              </div>
            </Alert>
          )}

          {!checkResult ? (
            <div style={{ padding: '16px 0', color: 'var(--text-muted)' }}>
              {t(
                'اضغط "فحص التحديثات الآن" للتحقق من وجود إصدار أحدث على القناة المحددة.',
                'Click "Check for Updates" to check the selected channel.',
              )}
            </div>
          ) : !checkResult.update_available ? (
            <div style={{ display: 'grid', gap: 10 }}>
              <Alert tone="good">
                {t(
                  `النظام محدّث بالكامل على الإصدار ${checkResult.current_version}.`,
                  `System is up to date on ${checkResult.current_version}.`,
                )}
              </Alert>
              {checkResult.full_setup_url && (
                <div style={{ fontSize: '0.86rem' }}>
                  {t('رابط المُثبّت الشامل الكامل للأجهزة الجديدة:', 'Full all-in-one Setup link for new PCs:')}{' '}
                  <a href={checkResult.full_setup_url} target="_blank" rel="noreferrer">
                    {checkResult.full_setup_filename ?? 'Setup.exe'} ({formatBytes(checkResult.full_setup_size)})
                  </a>
                </div>
              )}
            </div>
          ) : (
            <div style={{ display: 'grid', gap: 12 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
                <div>
                  <strong style={{ fontSize: '1.1rem' }} dir="ltr">
                    {checkResult.current_version} → {checkResult.latest_version}
                  </strong>
                </div>
                <Badge tone={modeInfo.tone}>{modeInfo.label}</Badge>
              </div>

              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))',
                  gap: 8,
                  padding: 10,
                  borderRadius: 8,
                  background: 'rgba(255,255,255,0.03)',
                  border: '1px solid var(--border-subtle)',
                  fontSize: '0.86rem',
                }}
              >
                <div>
                  <div style={{ color: 'var(--text-muted)' }}>{t('ملفات متغيرة', 'Changed files')}</div>
                  <strong className="ids-num">{checkResult.changed_files_count}</strong>
                </div>
                <div>
                  <div style={{ color: 'var(--text-muted)' }}>{t('حجم التنزيل الفعلي', 'Transfer size')}</div>
                  <strong className="ids-num">{formatBytes(checkResult.download_size)}</strong>
                </div>
                <div>
                  <div style={{ color: 'var(--text-muted)' }}>{t('المُثبّت الشامل الكامل', 'Full Setup size')}</div>
                  <strong className="ids-num">{formatBytes(checkResult.full_setup_size)}</strong>
                </div>
                <div>
                  <div style={{ color: 'var(--text-muted)' }}>{t('نسبة التوفير', 'Bandwidth saved')}</div>
                  <strong className="ids-num" style={{ color: 'var(--good)' }}>
                    {checkResult.savings_percent}%
                  </strong>
                </div>
              </div>

              {checkResult.notes && (
                <div
                  style={{
                    padding: 10,
                    borderRadius: 8,
                    background: 'rgba(0,0,0,0.2)',
                    fontSize: '0.85rem',
                    whiteSpace: 'pre-wrap',
                  }}
                >
                  {checkResult.notes}
                </div>
              )}

              <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
                {checkResult.transfer_mode !== 'full_setup' && checkResult.transfer_mode !== 'none' && (
                  <Button
                    variant="primary"
                    icon="download"
                    loading={downloading}
                    onClick={() => void handleDownloadAndStage()}
                  >
                    {t(
                      `تحميل التحديث التفاضلي (${formatBytes(checkResult.download_size)})`,
                      `Download Delta (${formatBytes(checkResult.download_size)})`,
                    )}
                  </Button>
                )}
                {checkResult.full_setup_url && (
                  <a
                    href={checkResult.full_setup_url}
                    target="_blank"
                    rel="noreferrer"
                    className="ids-btn ids-btn-secondary"
                    style={{ textDecoration: 'none', display: 'inline-flex', alignItems: 'center', gap: 6 }}
                  >
                    {t(
                      `المُثبّت الكامل (${formatBytes(checkResult.full_setup_size)})`,
                      `Full Setup (${formatBytes(checkResult.full_setup_size)})`,
                    )}
                  </a>
                )}
              </div>
            </div>
          )}
        </Surface>

        <div style={{ display: 'grid', gap: 16 }}>
          <Surface
            title={t('التحديث المحلي بدون إنترنت (Offline Patch)', 'Offline Local Patch Import')}
            subtitle={t(
              'استورد ملف .injzpatch أو app-files.zip مباشرة لتحديث الفروع المعزولة',
              'Import a .injzpatch binary delta or app-files.zip package directly',
            )}
          >
            <div style={{ display: 'grid', gap: 10 }}>
              <Input
                label={t('رقم الإصدار الهدف (اختياري عند رفع app-files.zip)', 'Target Version (optional for bundle zip)')}
                value={localTargetVer}
                onChange={(e) => setLocalTargetVer(e.target.value)}
                dir="ltr"
                mono
                placeholder="1.0.0"
              />
              <label
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  gap: 8,
                  padding: '10px 14px',
                  borderRadius: 8,
                  border: '1px dashed var(--border-strong)',
                  cursor: uploadingLocal ? 'wait' : 'pointer',
                  fontSize: '0.9rem',
                }}
              >
                <input
                  type="file"
                  accept=".injzpatch,.zip"
                  style={{ display: 'none' }}
                  disabled={uploadingLocal}
                  onChange={(e) => void handleLocalPatchSelect(e)}
                />
                {uploadingLocal
                  ? t('جاري التحقق من الحزمة وتجهيز الملفات...', 'Verifying & staging patch...')
                  : t('اختيار ملف .injzpatch أو app-files.zip', 'Select .injzpatch or app-files.zip')}
              </label>
            </div>
          </Surface>

          <Surface
            title={t('تفضيلات التحديث ومصدر الحزم', 'Update Preferences & Source')}
            subtitle={t(
              'التحكم في الفحص التلقائي للتحديثات (مع إعدادات المصدر المتقدمة للدعم الفني)',
              'Automatic update checking and advanced support source settings',
            )}
          >
            <form onSubmit={(e) => void handleSaveSettings(e)} style={{ display: 'grid', gap: 10 }}>
              <Switch
                checked={autoCheck}
                onChange={setAutoCheck}
                label={t('فحص التحديثات تلقائياً في الخلفية', 'Check for updates automatically')}
              />

              <div>
                <Button
                  type="button"
                  size="compact"
                  variant="ghost"
                  onClick={() => setShowAdvancedSource((prev) => !prev)}
                >
                  {showAdvancedSource
                    ? t('إخفاء إعدادات الدعم الفني المتقدمة', 'Hide Advanced Support Settings')
                    : t('إعدادات متقدمة للدعم الفني (مصدر التحديث)', 'Advanced Support Settings (Update Source)')}
                </Button>
              </div>

              {showAdvancedSource && (
                <div style={{ display: 'grid', gap: 10, padding: 12, borderRadius: 10, border: '1px solid var(--ids-border)' }}>
                  <Input
                    label={t('مستودع GitHub (owner/repo)', 'GitHub Repository (owner/repo)')}
                    value={githubRepo}
                    onChange={(e) => setGithubRepo(e.target.value)}
                    dir="ltr"
                    mono
                  />
                  <Input
                    label={t('رابط خادم التحديثات المخصص (اختياري)', 'Custom HTTPS Feed URL (Optional)')}
                    value={customFeedUrl}
                    onChange={(e) => setCustomFeedUrl(e.target.value)}
                    dir="ltr"
                    mono
                    placeholder="https://updates.example.com/injezly/feed.json"
                  />
                  <Input
                    label={t(
                      config?.has_github_token
                        ? 'رمز التحديث الخاص (محفوظ — اتركه فارغاً للإبقاء عليه)'
                        : 'رمز الوصول الخاص للتحديثات (اختياري)',
                      config?.has_github_token
                        ? 'Private Update Token (Stored — leave blank to keep)'
                        : 'Private Update Token (Optional)',
                    )}
                    type="password"
                    value={githubToken}
                    onChange={(e) => setGithubToken(e.target.value)}
                    dir="ltr"
                    mono
                    placeholder="github_pat_..."
                  />
                </div>
              )}

              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <Button type="submit" variant="primary" loading={savingConfig}>
                  {t('حفظ الإعدادات', 'Save Feed Settings')}
                </Button>
                {config?.has_github_token && (
                  <Button variant="secondary" disabled={savingConfig} onClick={() => void handleClearToken()}>
                    {t('مسح الرمز', 'Clear Token')}
                  </Button>
                )}
              </div>
            </form>
          </Surface>
        </div>
      </div>
    </div>
  );
}
