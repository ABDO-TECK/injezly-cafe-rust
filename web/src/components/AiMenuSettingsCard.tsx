import { useCallback, useEffect, useState } from 'react';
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
  type AiConnectionTestResult,
  type AiMenuProvider,
  type OwnerAiSettings,
} from '../lib/api';
import { useI18n } from '../lib/i18n';

const PROVIDER_DEFAULTS: Record<AiMenuProvider, { url: string; model: string; presets: string[] }> = {
  gemini: {
    url: 'https://generativelanguage.googleapis.com',
    model: 'gemini-helium',
    presets: ['gemini-helium', 'gemini-3.5-flash-lite', 'gemini-4-neon'],
  },
  openai_compatible: {
    url: 'https://api.openai.com/v1',
    model: 'gpt-4o-mini',
    presets: ['gpt-4o-mini', 'gpt-4o'],
  },
  ollama: {
    url: 'http://127.0.0.1:11434',
    model: 'qwen2.5vl',
    presets: ['qwen2.5vl', 'gemma4', 'llama3.2-vision'],
  },
  injezly_proxy: {
    url: '',
    model: 'default',
    presets: ['default'],
  },
};

export function AiMenuSettingsCard() {
  const { t, lang } = useI18n();
  const { pushToast } = useToast();

  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [settings, setSettings] = useState<OwnerAiSettings | null>(null);

  const [enabled, setEnabled] = useState(true);
  const [provider, setProvider] = useState<AiMenuProvider>('gemini');
  const [model, setModel] = useState('gemini-helium');
  const [baseUrl, setBaseUrl] = useState('https://generativelanguage.googleapis.com');
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [clearKeyFlag, setClearKeyFlag] = useState(false);
  const [testResult, setTestResult] = useState<AiConnectionTestResult | null>(null);

  const loadSettings = useCallback(async () => {
    setLoading(true);
    try {
      const data = await apiClient.getOwnerAiSettings();
      setSettings(data);
      setEnabled(data.enabled);
      setProvider(data.provider);
      setModel(data.model);
      setBaseUrl(data.base_url);
      setApiKeyInput('');
      setClearKeyFlag(false);
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر تحميل إعدادات الذكاء الاصطناعي', 'Failed to load AI settings'),
        'bad',
      );
    } finally {
      setLoading(false);
    }
  }, [pushToast, t]);

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  const handleProviderChange = (next: AiMenuProvider) => {
    setProvider(next);
    setBaseUrl(PROVIDER_DEFAULTS[next].url);
    setModel(PROVIDER_DEFAULTS[next].model);
    setTestResult(null);
  };

  const handleSave = async () => {
    setSaving(true);
    setTestResult(null);
    try {
      const saved = await apiClient.saveOwnerAiSettings({
        enabled,
        provider,
        model: model.trim(),
        base_url: baseUrl.trim(),
        api_key: apiKeyInput.trim() || undefined,
        clear_api_key: clearKeyFlag,
      });
      setSettings(saved);
      setApiKeyInput('');
      setClearKeyFlag(false);
      pushToast(
        t(
          'تم حفظ إعدادات الذكاء الاصطناعي وتشفير المفتاح بـ AES-256-GCM',
          'AI settings saved and API key encrypted with AES-256-GCM',
        ),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر حفظ إعدادات الذكاء الاصطناعي', 'Failed to save AI settings'),
        'bad',
      );
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      const result = await apiClient.testOwnerAiSettings({
        enabled,
        provider,
        model: model.trim(),
        base_url: baseUrl.trim(),
        api_key: apiKeyInput.trim() || undefined,
        clear_api_key: clearKeyFlag,
        ui_lang: lang,
      });
      setTestResult(result);
      pushToast(t(result.message_ar, result.message_en), result.ok ? 'good' : 'warn');
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر اختبار الاتصال بالمزوّد', 'Failed to test provider connection'),
        'bad',
      );
    } finally {
      setTesting(false);
    }
  };

  const presets = PROVIDER_DEFAULTS[provider].presets;
  const keyOptional = provider === 'ollama';

  return (
    <Surface
      title={t('محرك قراءة المنيو الذكي (AI)', 'Smart Menu Import AI Engine')}
      subtitle={t(
        'إعداد مزوّد الذكاء الاصطناعي لتحليل صور وملفات PDF للمنيو وإضافة الفئات والأصناف والأحجام والإضافات تلقائياً',
        'Configure the Vision AI provider for extracting categories, items, sizes, and add-ons from menu photos and PDFs',
      )}
      action={
        settings && (
          <Badge tone={settings.ready_for_vision ? 'good' : 'warn'}>
            {settings.ready_for_vision
              ? t('جاهز لتحليل الصور وPDF', 'Vision Ready')
              : t('بحاجة لإعداد المفتاح أو Ollama', 'Setup Needed')}
          </Badge>
        )
      }
    >
      {loading ? (
        <div style={{ color: 'var(--ids-muted)', padding: '12px 0' }}>
          {t('جاري تحميل الإعدادات...', 'Loading settings...')}
        </div>
      ) : (
        <div style={{ display: 'grid', gap: 16 }}>
          <Alert tone="info">
            {t(
              'يُحفظ مفتاح API مشفّراً داخل قاعدة البيانات باستخدام AES-256-GCM ولا يُعرض مجدداً ولا يُضمَّن في ملفات البرنامج. كما يعمل استيراد النص/CSV محلياً بدون إنترنت دائماً.',
              'Your API key is encrypted at rest using AES-256-GCM, never exposed back to the browser, and never bundled in executables. Offline Text/CSV import always works without internet.',
            )}
          </Alert>

          <div style={{ display: 'grid', gap: 4 }}>
            <Switch
              label={t('تفعيل التحليل الذكي للصور وPDF', 'Enable Vision AI Menu Analysis')}
              checked={enabled}
              onChange={setEnabled}
            />
            <span style={{ fontSize: 12, color: 'var(--ids-muted)' }}>
              {t(
                'متاح للمالك ومدير الفرع داخل صفحة القائمة والوحدات',
                'Available to Owner and Branch Manager inside Catalog & Units',
              )}
            </span>
          </div>

          <div className="own-form-2">
            <Select
              label={t('مزوّد الذكاء الاصطناعي', 'AI Provider')}
              value={provider}
              onChange={(e) => handleProviderChange(e.target.value as AiMenuProvider)}
              options={[
                {
                  value: 'gemini',
                  label: t(
                    'Google Gemini API (موصى به — يدعم PDF مباشرةً)',
                    'Google Gemini API (Recommended — Direct PDF)',
                  ),
                },
                {
                  value: 'openai_compatible',
                  label: t(
                    'OpenAI / متوافق (OpenRouter, Groq...)',
                    'OpenAI-Compatible (OpenRouter, Groq...)',
                  ),
                },
                {
                  value: 'ollama',
                  label: t(
                    'Ollama محلي (بدون إنترنت 100%)',
                    'Ollama Local (100% Offline)',
                  ),
                },
                {
                  value: 'injezly_proxy',
                  label: t(
                    'Injezly AI Proxy (بوابة مركزية اختيارية)',
                    'Injezly AI Proxy (Optional Managed Gateway)',
                  ),
                },
              ]}
            />

            <Input
              label={t('اسم الموديل', 'Model ID')}
              value={model}
              onChange={(e) => setModel(e.target.value)}
              placeholder={PROVIDER_DEFAULTS[provider].model}
            />
          </div>

          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
            <span style={{ fontSize: 11, color: 'var(--ids-muted)' }}>
              {t('موديلات مقترحة:', 'Presets:')}
            </span>
            {presets.map((p) => (
              <Button
                key={p}
                size="compact"
                variant={model === p ? 'primary' : 'secondary'}
                onClick={() => setModel(p)}
              >
                {p}
              </Button>
            ))}
          </div>

          <Input
            label={t('رابط الخادم (Base URL)', 'Provider Base URL')}
            value={baseUrl}
            onChange={(e) => setBaseUrl(e.target.value)}
            placeholder={PROVIDER_DEFAULTS[provider].url || 'https://injezly-ai-proxy.<account>.workers.dev'}
            dir="ltr"
          />

          {provider === 'injezly_proxy' && (
            <Alert tone="info">
              {t(
                'بوابة Injezly AI Proxy الرسمية (Cloudflare Worker) تحمي مفتاح Gemini على الخادم وتطبّق حصة عادلة لكل جهاز. حقل المفتاح اختياري إلا إذا فعّلت PROXY_CLIENT_TOKEN على الخادم.',
                'The official Injezly AI Proxy (Cloudflare Worker) keeps the Gemini API key server-side with fair per-device quotas. The API key field is optional unless PROXY_CLIENT_TOKEN is enabled.',
              )}
            </Alert>
          )}

          {!keyOptional && (
            <div style={{ display: 'grid', gap: 8 }}>
              <div style={{ display: 'flex', alignItems: 'flex-end', gap: 8, flexWrap: 'wrap' }}>
                <div style={{ flex: '1 1 280px', minWidth: 0 }}>
                  <Input
                    type="password"
                    label={t('مفتاح API (مشفّر عند الحفظ)', 'API Key (Encrypted on Save)')}
                    value={apiKeyInput}
                    onChange={(e) => {
                      setApiKeyInput(e.target.value);
                      if (e.target.value.trim()) setClearKeyFlag(false);
                    }}
                    placeholder={
                      settings?.has_api_key && !clearKeyFlag
                        ? t('اتركه فارغاً للإبقاء على المفتاح المحفوظ', 'Leave blank to keep saved key')
                        : 'AIza... / sk-...'
                    }
                    dir="ltr"
                  />
                </div>
                {provider === 'gemini' && (
                  <a
                    href="https://aistudio.google.com/apikey"
                    target="_blank"
                    rel="noopener noreferrer"
                    className="ids-btn ids-btn-secondary"
                    style={{ textDecoration: 'none', whiteSpace: 'nowrap' }}
                  >
                    {t('احصل على مفتاح مجاني ↗', 'Get Free API Key ↗')}
                  </a>
                )}
              </div>
              {settings?.has_api_key && !clearKeyFlag && (
                <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                  <Badge tone="good">
                    {t('مفتاح محفوظ ومشفّر (AES-256-GCM)', 'Saved & Encrypted (AES-256-GCM)')}:{' '}
                    <span className="ids-num" dir="ltr">
                      {settings.api_key_masked || '••••••'}
                    </span>
                  </Badge>
                  <Button
                    size="compact"
                    variant="danger"
                    onClick={() => setClearKeyFlag(true)}
                  >
                    {t('مسح المفتاح المحفوظ', 'Clear Saved Key')}
                  </Button>
                </div>
              )}
              {clearKeyFlag && (
                <Alert tone="warn">
                  {t(
                    'سيتم مسح المفتاح المحفوظ عند الضغط على «حفظ الإعدادات».',
                    'The saved API key will be cleared when you click Save Settings.',
                  )}
                </Alert>
              )}
            </div>
          )}

          {testResult && (
            <Alert tone={testResult.ok ? 'good' : 'warn'}>
              <strong>{t(testResult.message_ar, testResult.message_en)}</strong>
            </Alert>
          )}

          <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
            <Button
              variant="secondary"
              icon="refresh"
              loading={testing}
              onClick={() => void handleTest()}
            >
              {t('اختبار الاتصال', 'Test Connection')}
            </Button>
            <Button
              variant="primary"
              icon="check"
              loading={saving}
              onClick={() => void handleSave()}
            >
              {t('حفظ الإعدادات', 'Save Settings')}
            </Button>
          </div>
        </div>
      )}
    </Surface>
  );
}
