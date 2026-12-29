import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Badge,
  Button,
  Dialog,
  Input,
  MultiSelect,
  Pagination,
  Select,
  Switch,
  useToast,
} from './iids';
import {
  apiClient,
  ApiError,
  type MenuImportCommitResult,
  type MenuImportFileInput,
  type MenuImportStatus,
  type OwnerBranch,
} from '../lib/api';
import { useI18n } from '../lib/i18n';

interface SelectedFileItem extends MenuImportFileInput {
  id: string;
  previewUrl: string | null;
  sizeLabel: string;
}

interface EditableCategory {
  selected: boolean;
  temp_id: string;
  name: string;
  name_ar: string;
  name_en: string;
  description: string;
  existing_category_id: number | null;
}

interface EditableVariant {
  size: string;
  price: string;
}

interface EditableProduct {
  selected: boolean;
  id: string;
  name: string;
  description: string;
  category_temp_id: string;
  price: string;
  use_variants: boolean;
  variants: EditableVariant[];
  requires_barista: boolean;
  existing_product_id: number | null;
  warning: string | null;
}

interface EditableModifierGroup {
  selected: boolean;
  id: string;
  name: string;
  selection_mode: 'single' | 'multiple';
  is_required: boolean;
  options: Array<{ name: string; price: string }>;
  category_temp_ids: string[];
  product_names: string[];
}

export interface MenuImportModalProps {
  open: boolean;
  onClose: () => void;
  mode: 'owner' | 'manager';
  branchId?: number | null;
  branches?: OwnerBranch[];
  onCommitted: () => void | Promise<void>;
}

const SAMPLE_MENU_TEXT = `# قهوة ساخنة
إسبريسو دبل - 55
كابتشينو: وسط 75 / كبير 95
فلات وايت - 90

# مشروبات باردة
آيس سبانيش لاتيه: وسط 105 / كبير 125
كولد برو - 95

# حلويات
تشيز كيك سان سيباستيان - 135

+ شوت إضافي - 15
+ حليب شوفان - 20`;

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(new Error('Failed to read file'));
    reader.readAsDataURL(file);
  });
}

async function compressImageIfNeeded(
  file: File,
): Promise<{ mime: string; base64: string; preview: string }> {
  const dataUrl = await readFileAsDataUrl(file);
  if (file.type === 'application/pdf') {
    const base64 = dataUrl.includes(',') ? dataUrl.split(',')[1] : dataUrl;
    return { mime: 'application/pdf', base64, preview: '' };
  }

  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const maxDim = 2048;
      let w = img.width;
      let h = img.height;
      if (w > maxDim || h > maxDim) {
        const ratio = Math.min(maxDim / w, maxDim / h);
        w = Math.max(1, Math.round(w * ratio));
        h = Math.max(1, Math.round(h * ratio));
      }
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext('2d');
      if (!ctx) {
        const raw = dataUrl.includes(',') ? dataUrl.split(',')[1] : dataUrl;
        resolve({ mime: file.type || 'image/jpeg', base64: raw, preview: dataUrl });
        return;
      }
      ctx.drawImage(img, 0, 0, w, h);
      const outUrl = canvas.toDataURL('image/jpeg', 0.88);
      const base64 = outUrl.includes(',') ? outUrl.split(',')[1] : outUrl;
      resolve({ mime: 'image/jpeg', base64, preview: outUrl });
    };
    img.onerror = () => {
      const raw = dataUrl.includes(',') ? dataUrl.split(',')[1] : dataUrl;
      resolve({ mime: file.type || 'image/jpeg', base64: raw, preview: dataUrl });
    };
    img.src = dataUrl;
  });
}

export function MenuImportModal({
  open,
  onClose,
  mode,
  branchId = null,
  branches = [],
  onCommitted,
}: MenuImportModalProps) {
  const { t, lang } = useI18n();
  const { pushToast } = useToast();

  const [step, setStep] = useState<'input' | 'review' | 'done'>('input');
  const [inputTab, setInputTab] = useState<'upload' | 'camera' | 'text'>('upload');
  const [status, setStatus] = useState<MenuImportStatus | null>(null);
  const [files, setFiles] = useState<SelectedFileItem[]>([]);
  const [rawText, setRawText] = useState('');
  const [useAiForText, setUseAiForText] = useState(false);
  const [analyzing, setAnalyzing] = useState(false);
  const [committing, setCommitting] = useState(false);
  const [dragActive, setDragActive] = useState(false);

  // Quick 30-second Gemini setup state (Owner only)
  const [quickKey, setQuickKey] = useState('');
  const [savingQuickKey, setSavingQuickKey] = useState(false);

  // Camera state
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const [cameraActive, setCameraActive] = useState(false);
  const [cameraError, setCameraError] = useState<string | null>(null);

  // Review state
  const [warnings, setWarnings] = useState<string[]>([]);
  const [categories, setCategories] = useState<EditableCategory[]>([]);
  const [products, setProducts] = useState<EditableProduct[]>([]);
  const [modifierGroups, setModifierGroups] = useState<EditableModifierGroup[]>([]);
  const [targetBranchIds, setTargetBranchIds] = useState<number[]>([]);
  const [duplicatePolicy, setDuplicatePolicy] = useState<'skip' | 'update_existing' | 'create_new'>('skip');
  const [providerUsed, setProviderUsed] = useState('');
  const [commitResult, setCommitResult] = useState<MenuImportCommitResult | null>(null);

  // Wide Landscape Review UI State
  const [reviewTab, setReviewTab] = useState<'products' | 'categories' | 'modifiers'>('products');
  const [reviewCategoryFilter, setReviewCategoryFilter] = useState<string>('all');
  const [reviewSearch, setReviewSearch] = useState('');
  const [onlyWarnings, setOnlyWarnings] = useState(false);
  const [reviewPage, setReviewPage] = useState(1);
  const [reviewPageSize, setReviewPageSize] = useState(15);
  const [expandedVariantProductId, setExpandedVariantProductId] = useState<string | null>(null);

  const stopCamera = useCallback(() => {
    if (streamRef.current) {
      streamRef.current.getTracks().forEach((tr) => tr.stop());
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
    setCameraActive(false);
  }, []);

  const refreshStatus = useCallback(async () => {
    try {
      const st = await apiClient.getMenuImportStatus();
      setStatus(st);
    } catch {
      setStatus(null);
    }
  }, []);

  useEffect(() => {
    if (!open) {
      stopCamera();
      return;
    }
    setStep('input');
    setCommitResult(null);
    setCameraError(null);
    setQuickKey('');
    if (mode === 'owner') {
      setTargetBranchIds(branches.map((b) => b.id));
    } else if (branchId) {
      setTargetBranchIds([branchId]);
    }
    void refreshStatus();
  }, [open, mode, branchId, branches, stopCamera, refreshStatus]);

  useEffect(() => {
    setReviewPage(1);
  }, [reviewCategoryFilter, reviewSearch, onlyWarnings, reviewTab]);

  useEffect(() => {
    if (inputTab !== 'camera' || !open || step !== 'input') {
      stopCamera();
      return;
    }
    let cancelled = false;
    setCameraError(null);
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
      setCameraError(
        t(
          'هذا المتصفح لا يدعم تشغيل الكاميرا مباشرةً — استخدم تبويب رفع الصور.',
          'Camera capture is not supported in this browser — use File Upload instead.',
        ),
      );
      return;
    }
    void navigator.mediaDevices
      .getUserMedia({ video: { facingMode: { ideal: 'environment' } }, audio: false })
      .then((stream) => {
        if (cancelled) {
          stream.getTracks().forEach((tr) => tr.stop());
          return;
        }
        streamRef.current = stream;
        if (videoRef.current) {
          videoRef.current.srcObject = stream;
          void videoRef.current.play().catch(() => undefined);
        }
        setCameraActive(true);
      })
      .catch(() => {
        if (!cancelled) {
          setCameraError(
            t(
              'تعذر الوصول إلى الكاميرا — تأكد من منح الإذن أو ارفع صورة من الجهاز.',
              'Unable to access camera — check permissions or upload an image file.',
            ),
          );
        }
      });

    return () => {
      cancelled = true;
      stopCamera();
    };
  }, [inputTab, open, step, stopCamera, t]);

  const handleQuickSaveGemini = async () => {
    const trimmed = quickKey.trim();
    if (!trimmed) {
      pushToast(t('ألصق مفتاح Gemini API أولاً', 'Paste your Gemini API key first'), 'warn');
      return;
    }
    setSavingQuickKey(true);
    try {
      await apiClient.saveOwnerAiSettings({
        enabled: true,
        provider: 'gemini',
        model: 'gemini-helium',
        base_url: 'https://generativelanguage.googleapis.com',
        api_key: trimmed,
        clear_api_key: false,
      });
      setQuickKey('');
      await refreshStatus();
      pushToast(
        t(
          'تم تفعيل Google Gemini بنجاح وتشفير المفتاح — يمكنك تحليل المنيو الآن!',
          'Google Gemini activated & key encrypted — you can analyze your menu now!',
        ),
        'good',
      );
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر حفظ المفتاح', 'Failed to save API key'),
        'bad',
      );
    } finally {
      setSavingQuickKey(false);
    }
  };

  const handleAddFiles = async (list: FileList | File[]) => {
    const incoming = Array.from(list);
    const remaining = Math.max(0, 8 - files.length);
    if (remaining === 0) {
      pushToast(t('الحد الأقصى 8 ملفات في التحليل الواحد', 'Maximum 8 files per analysis'), 'warn');
      return;
    }
    const added: SelectedFileItem[] = [];
    for (const file of incoming.slice(0, remaining)) {
      const okType =
        file.type === 'image/jpeg' ||
        file.type === 'image/png' ||
        file.type === 'image/webp' ||
        file.type === 'application/pdf';
      if (!okType) {
        pushToast(
          t(`صيغة غير مدعومة: ${file.name}`, `Unsupported format: ${file.name}`),
          'warn',
        );
        continue;
      }
      const processed = await compressImageIfNeeded(file);
      added.push({
        id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
        mime_type: processed.mime,
        data_base64: processed.base64,
        filename: file.name,
        previewUrl: processed.preview || null,
        sizeLabel: formatBytes(file.size),
      });
    }
    if (added.length > 0) {
      setFiles((prev) => [...prev, ...added]);
    }
  };

  const handleCaptureCamera = () => {
    const video = videoRef.current;
    if (!video || !video.videoWidth) return;
    if (files.length >= 8) {
      pushToast(t('وصلت للحد الأقصى (8 صور)', 'Reached max limit (8 images)'), 'warn');
      return;
    }
    const canvas = document.createElement('canvas');
    const maxDim = 2048;
    let w = video.videoWidth;
    let h = video.videoHeight;
    if (w > maxDim || h > maxDim) {
      const ratio = Math.min(maxDim / w, maxDim / h);
      w = Math.round(w * ratio);
      h = Math.round(h * ratio);
    }
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.drawImage(video, 0, 0, w, h);
    const dataUrl = canvas.toDataURL('image/jpeg', 0.9);
    const base64 = dataUrl.split(',')[1] || '';
    setFiles((prev) => [
      ...prev,
      {
        id: `cam-${Date.now()}`,
        mime_type: 'image/jpeg',
        data_base64: base64,
        filename: `menu-camera-${prev.length + 1}.jpg`,
        previewUrl: dataUrl,
        sizeLabel: formatBytes(Math.round((base64.length * 3) / 4)),
      },
    ]);
    pushToast(t('تم التقاط صفحة المنيو وإضافتها', 'Menu page captured and added'), 'good');
  };

  const handleAnalyze = async () => {
    const isTextMode = inputTab === 'text';
    if (!isTextMode && files.length === 0) {
      pushToast(t('أضف صورة أو ملف PDF أولاً', 'Add an image or PDF first'), 'warn');
      return;
    }
    if (isTextMode && !rawText.trim()) {
      pushToast(t('الصق نص أو CSV المنيو أولاً', 'Paste menu text or CSV first'), 'warn');
      return;
    }

    setAnalyzing(true);
    try {
      const draft = await apiClient.analyzeMenuImport({
        files: isTextMode
          ? []
          : files.map((f) => ({
              mime_type: f.mime_type,
              data_base64: f.data_base64,
              filename: f.filename,
            })),
        raw_text: isTextMode ? rawText : undefined,
        use_ai_for_text: isTextMode && useAiForText,
        language_hint: 'ar/en',
        ui_lang: lang,
        branch_id: mode === 'manager' ? branchId : null,
      });

      setWarnings(draft.warnings || []);
      setProviderUsed(`${draft.provider_used} (${draft.model_used})`);
      setCategories(
        draft.categories.map((c) => ({
          selected: true,
          temp_id: c.temp_id,
          name: c.name,
          name_ar: c.name_ar || '',
          name_en: c.name_en || '',
          description: c.description || '',
          existing_category_id: c.existing_category_id,
        })),
      );
      setProducts(
        draft.products.map((p, idx) => ({
          selected: true,
          id: `prod-${idx}`,
          name: p.name,
          description: p.description || '',
          category_temp_id: p.category_temp_id || '',
          price: String(p.price ?? '0'),
          use_variants: p.use_variants,
          variants: (p.variants || []).map((v) => ({ size: v.size, price: String(v.price ?? '0') })),
          requires_barista: p.requires_barista,
          existing_product_id: p.existing_product_id,
          warning: p.warning,
        })),
      );
      setModifierGroups(
        draft.modifier_groups.map((g, idx) => ({
          selected: true,
          id: `mod-${idx}`,
          name: g.name,
          selection_mode: g.selection_mode === 'single' ? 'single' : 'multiple',
          is_required: g.is_required,
          options: g.options.map((o) => ({ name: o.name, price: String(o.price ?? '0') })),
          category_temp_ids: g.category_temp_ids || [],
          product_names: g.product_names || [],
        })),
      );
      setReviewTab('products');
      setReviewCategoryFilter('all');
      setReviewSearch('');
      setOnlyWarnings(false);
      setReviewPage(1);
      setExpandedVariantProductId(null);
      stopCamera();
      setStep('review');
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t(
              'فشل تحليل المنيو — تحقق من الملف أو إعدادات المزوّد',
              'Menu analysis failed — check file or provider settings',
            ),
        'bad',
      );
    } finally {
      setAnalyzing(false);
    }
  };

  const selectedCounts = useMemo(() => {
    const cats = categories.filter((c) => c.selected).length;
    const prods = products.filter((p) => p.selected).length;
    const vars = products
      .filter((p) => p.selected && p.use_variants)
      .reduce((acc, p) => acc + p.variants.length, 0);
    const mods = modifierGroups.filter((g) => g.selected).length;
    const warnCount = products.filter(
      (p) => p.selected && (p.warning || Number(p.price) === 0),
    ).length;
    return { cats, prods, vars, mods, warnCount };
  }, [categories, products, modifierGroups]);

  const productCountByCat = useMemo(() => {
    const counts = new Map<string, number>();
    let uncategorized = 0;
    for (const p of products) {
      if (!p.category_temp_id) {
        uncategorized++;
      } else {
        counts.set(p.category_temp_id, (counts.get(p.category_temp_id) ?? 0) + 1);
      }
    }
    return { counts, uncategorized };
  }, [products]);

  const filteredReviewProducts = useMemo(() => {
    const q = reviewSearch.trim().toLowerCase();
    return products.filter((p) => {
      if (reviewCategoryFilter === '__uncategorized__' && p.category_temp_id) return false;
      if (
        reviewCategoryFilter !== 'all' &&
        reviewCategoryFilter !== '__uncategorized__' &&
        p.category_temp_id !== reviewCategoryFilter
      ) {
        return false;
      }
      if (onlyWarnings && !p.warning && Number(p.price) !== 0) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.variants.some((v) => v.size.toLowerCase().includes(q))
      );
    });
  }, [products, reviewCategoryFilter, reviewSearch, onlyWarnings]);

  const paginatedReviewProducts = useMemo(() => {
    const start = (reviewPage - 1) * reviewPageSize;
    return filteredReviewProducts.slice(start, start + reviewPageSize);
  }, [filteredReviewProducts, reviewPage, reviewPageSize]);

  const allVisibleProductsSelected =
    filteredReviewProducts.length > 0 && filteredReviewProducts.every((p) => p.selected);

  const handleToggleVisibleProducts = () => {
    const visibleIds = new Set(filteredReviewProducts.map((p) => p.id));
    const nextVal = !allVisibleProductsSelected;
    setProducts((prev) =>
      prev.map((p) => (visibleIds.has(p.id) ? { ...p, selected: nextVal } : p)),
    );
  };

  const handleCommit = async () => {
    const finalBranches =
      mode === 'manager' && branchId
        ? [branchId]
        : targetBranchIds.length > 0
          ? targetBranchIds
          : branches.map((b) => b.id);

    if (finalBranches.length === 0) {
      pushToast(t('اختر فرعاً واحداً على الأقل', 'Select at least one branch'), 'warn');
      return;
    }

    setCommitting(true);
    try {
      const result = await apiClient.commitMenuImport({
        branch_ids: finalBranches,
        duplicate_policy: duplicatePolicy,
        categories: categories
          .filter((c) => c.selected && c.name.trim())
          .map((c) => ({
            temp_id: c.temp_id,
            name: c.name.trim(),
            name_ar: c.name_ar.trim() || null,
            name_en: c.name_en.trim() || null,
            description: c.description.trim() || null,
            existing_category_id: c.existing_category_id,
          })),
        products: products
          .filter((p) => p.selected && p.name.trim())
          .map((p) => ({
            name: p.name.trim(),
            description: p.description.trim() || null,
            category_temp_id: p.category_temp_id || null,
            price: p.price.trim() || '0',
            use_variants: p.use_variants && p.variants.length > 0,
            variants: p.use_variants
              ? p.variants
                  .filter((v) => v.size.trim())
                  .map((v) => ({ size: v.size.trim(), price: v.price.trim() || '0' }))
              : [],
            requires_barista: p.requires_barista,
            existing_product_id: p.existing_product_id,
          })),
        modifier_groups: modifierGroups
          .filter((g) => g.selected && g.name.trim() && g.options.some((o) => o.name.trim()))
          .map((g) => ({
            name: g.name.trim(),
            selection_mode: g.selection_mode,
            is_required: g.is_required,
            options: g.options
              .filter((o) => o.name.trim())
              .map((o) => ({ name: o.name.trim(), price: o.price.trim() || '0' })),
            category_temp_ids: g.category_temp_ids,
            product_names: g.product_names,
          })),
      });
      setCommitResult(result);
      setStep('done');
      await onCommitted();
      pushToast(t('تم استيراد المنيو بنجاح!', 'Menu imported successfully!'), 'good');
    } catch (err) {
      pushToast(
        err instanceof ApiError
          ? err.message
          : t('تعذر حفظ المنيو المستورد', 'Failed to commit imported menu'),
        'bad',
      );
    } finally {
      setCommitting(false);
    }
  };

  const resetAndClose = () => {
    stopCamera();
    setFiles([]);
    setRawText('');
    setStep('input');
    onClose();
  };

  const categoryOptions = [
    { value: '', label: t('بدون فئة', 'No category') },
    ...categories.map((c) => ({ value: c.temp_id, label: c.name || c.temp_id })),
  ];

  return (
    <Dialog
      open={open}
      onClose={resetAndClose}
      size={step === 'review' ? 'xl' : 'lg'}
      className={step === 'review' ? 'mi-dialog-wide' : undefined}
      title={t(
        'استيراد المنيو الذكي (صورة / كاميرا / PDF / نص)',
        'Smart Menu Import (Photo / Camera / PDF / Text)',
      )}
      footer={
        step === 'input' ? (
          <>
            <Button variant="secondary" onClick={resetAndClose}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              icon="sparkles"
              loading={analyzing}
              onClick={() => void handleAnalyze()}
            >
              {t('تحليل المنيو الآن', 'Analyze Menu Now')}
            </Button>
          </>
        ) : step === 'review' ? (
          <>
            <Button variant="secondary" onClick={() => setStep('input')}>
              {t('رجوع للملفات', 'Back to Files')}
            </Button>
            <Button
              variant="primary"
              icon="check"
              loading={committing}
              disabled={
                selectedCounts.cats === 0 && selectedCounts.prods === 0 && selectedCounts.mods === 0
              }
              onClick={() => void handleCommit()}
            >
              {t(
                `اعتماد وإضافة (${selectedCounts.prods} صنف)`,
                `Import Selected (${selectedCounts.prods} items)`,
              )}
            </Button>
          </>
        ) : (
          <Button variant="primary" onClick={resetAndClose}>
            {t('إغلاق وتحديث القائمة', 'Done & Close')}
          </Button>
        )
      }
    >
      {step === 'input' && (
        <div className="mi-root">
          {status && !status.ready_for_vision && inputTab !== 'text' && (
            mode === 'owner' ? (
              <div className="mi-quick-setup">
                <div className="mi-quick-setup-head">
                  <div>
                    <strong style={{ fontSize: 13.5 }}>
                      {t(
                        'تفعيل سريع في 30 ثانية عبر Google Gemini (مجاني للبدء)',
                        '30-Second Quick Setup with Google Gemini (Free Tier)',
                      )}
                    </strong>
                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      {t(
                        'أضف مفتاح Gemini API مباشرة هنا ليُحفظ مشفراً بـ AES-256-GCM، أو استخدم تبويب النص/CSV بدون إنترنت.',
                        'Paste a Gemini API key here (encrypted with AES-256-GCM), or use the offline Text/CSV tab.',
                      )}
                    </div>
                  </div>
                  <a
                    href="https://aistudio.google.com/apikey"
                    target="_blank"
                    rel="noopener noreferrer"
                    className="ids-btn ids-btn-secondary ids-btn-compact"
                    style={{ textDecoration: 'none', whiteSpace: 'nowrap' }}
                  >
                    {t('1. احصل على مفتاح مجاناً ↗', '1. Get Free Key ↗')}
                  </a>
                </div>
                <div className="mi-quick-setup-row">
                  <div style={{ flex: '1 1 260px', minWidth: 0 }}>
                    <Input
                      type="password"
                      dir="ltr"
                      label={t('مفتاح Gemini API', 'Gemini API Key')}
                      placeholder="AIza..."
                      value={quickKey}
                      onChange={(e) => setQuickKey(e.target.value)}
                    />
                  </div>
                  <Button
                    variant="primary"
                    icon="check"
                    loading={savingQuickKey}
                    onClick={() => void handleQuickSaveGemini()}
                  >
                    {t('2. حفظ وتفعيل فوراً', '2. Save & Activate')}
                  </Button>
                </div>
              </div>
            ) : (
              <Alert tone="warn">
                {t(
                  'مزوّد الذكاء الاصطناعي غير مضبوط بعد — يمكن للمالك تفعيله من (الإعدادات ← الذكاء الاصطناعي والمنيو). يمكنك الآن استخدام تبويب «لصق نص / CSV» مجاناً بدون إنترنت.',
                  'Vision AI is not configured yet — Owner can set it up in (Settings → AI & Menu Import). You can also use "Paste Text / CSV" offline right now.',
                )}
              </Alert>
            )
          )}

          {status && status.ready_for_vision && (
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
              <Badge tone="good">
                {status.provider === 'injezly_proxy' ? (
                  t(
                    'خدمة إنجزلي السحابية جاهزة (تلقائياً بدون مفتاح)',
                    'Injezly Cloud AI Ready (Zero Setup)',
                  )
                ) : (
                  <>
                    {t('المزوّد النشط:', 'Active AI:')}{' '}
                    <span dir="ltr">{`${status.provider} · ${status.model}`}</span>
                  </>
                )}
              </Badge>
              {status.supports_direct_pdf && (
                <Badge tone="info">{t('يدعم PDF مباشرةً', 'Direct PDF Ready')}</Badge>
              )}
            </div>
          )}

          <div className="mi-tabs">
            <Button
              size="compact"
              variant={inputTab === 'upload' ? 'primary' : 'secondary'}
              icon="upload"
              onClick={() => setInputTab('upload')}
            >
              {t('رفع صور أو PDF', 'Upload Images / PDF')}
            </Button>
            <Button
              size="compact"
              variant={inputTab === 'camera' ? 'primary' : 'secondary'}
              icon="camera"
              onClick={() => setInputTab('camera')}
            >
              {t('تصوير بالكاميرا', 'Live Camera')}
            </Button>
            <Button
              size="compact"
              variant={inputTab === 'text' ? 'primary' : 'secondary'}
              icon="edit"
              onClick={() => setInputTab('text')}
            >
              {t('لصق نص / CSV (أوفلاين)', 'Paste Text / CSV (Offline)')}
            </Button>
          </div>

          {inputTab === 'upload' && (
            <label
              className={`mi-dropzone ${dragActive ? 'is-active' : ''}`}
              onDragOver={(e) => {
                e.preventDefault();
                setDragActive(true);
              }}
              onDragLeave={() => setDragActive(false)}
              onDrop={(e) => {
                e.preventDefault();
                setDragActive(false);
                if (e.dataTransfer.files?.length) {
                  void handleAddFiles(e.dataTransfer.files);
                }
              }}
            >
              <input
                type="file"
                accept="image/jpeg,image/png,image/webp,application/pdf"
                multiple
                style={{ display: 'none' }}
                onChange={(e) => {
                  if (e.target.files?.length) {
                    void handleAddFiles(e.target.files);
                  }
                  e.target.value = '';
                }}
              />
              <div style={{ fontWeight: 700, fontSize: 14 }}>
                {t(
                  'اسحب صور المنيو أو ملفات PDF هنا أو اضغط للاختيار',
                  'Drop menu photos or PDF files here, or click to browse',
                )}
              </div>
              <div style={{ fontSize: 12, color: 'var(--ids-muted)' }}>
                {t(
                  'يدعم حتى 8 صفحات (JPG, PNG, WebP, PDF) — يتم تحسين حجم الصور تلقائياً لرفع أسرع',
                  'Up to 8 pages (JPG, PNG, WebP, PDF) — images are auto-optimized for fast upload',
                )}
              </div>
            </label>
          )}

          {inputTab === 'camera' && (
            <div className="mi-camera-box">
              {cameraError ? (
                <Alert tone="warn">{cameraError}</Alert>
              ) : (
                <>
                  <video ref={videoRef} playsInline muted className="mi-camera-video" />
                  <div style={{ display: 'flex', justifyContent: 'center', gap: 10 }}>
                    <Button
                      variant="primary"
                      icon="camera"
                      disabled={!cameraActive}
                      onClick={handleCaptureCamera}
                    >
                      {t('التقاط صورة صفحة المنيو', 'Capture Menu Page')}
                    </Button>
                  </div>
                </>
              )}
            </div>
          )}

          {inputTab === 'text' && (
            <div style={{ display: 'grid', gap: 10 }}>
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  gap: 8,
                  flexWrap: 'wrap',
                }}
              >
                <span style={{ fontSize: 12, color: 'var(--ids-muted)' }}>
                  {t(
                    'يدعم العناوين (# فئة)، الأحجام (وسط 75 / كبير 95)، الإضافات (+ شوت إضافي - 15)، وملفات CSV',
                    'Supports headings (# Category), sizes (M 75 / L 95), add-ons (+ Extra Shot - 15), and CSV rows',
                  )}
                </span>
                <Button size="compact" variant="secondary" onClick={() => setRawText(SAMPLE_MENU_TEXT)}>
                  {t('إدراج مثال جاهز', 'Insert Sample Menu')}
                </Button>
              </div>
              <textarea
                className="mi-textarea"
                rows={9}
                value={rawText}
                onChange={(e) => setRawText(e.target.value)}
                placeholder={SAMPLE_MENU_TEXT}
              />
              {status?.ready_for_vision && (
                <Switch
                  label={t(
                    'استخدام الذكاء الاصطناعي لفهم النص الحر بدقة أعلى',
                    'Use Vision AI for smarter free-text parsing',
                  )}
                  checked={useAiForText}
                  onChange={setUseAiForText}
                />
              )}
            </div>
          )}

          {inputTab !== 'text' && files.length > 0 && (
            <div className="mi-file-grid">
              {files.map((f) => (
                <div key={f.id} className="mi-file-card">
                  {f.previewUrl ? (
                    <img src={f.previewUrl} alt={f.filename || 'menu'} className="mi-file-thumb" />
                  ) : (
                    <div className="mi-file-pdf">PDF</div>
                  )}
                  <div className="mi-file-meta">
                    <div className="mi-file-name">{f.filename}</div>
                    <div className="mi-file-size">{f.sizeLabel}</div>
                  </div>
                  <Button
                    size="compact"
                    variant="danger"
                    icon="trash"
                    aria-label={t('إزالة الملف', 'Remove file')}
                    onClick={() => setFiles((prev) => prev.filter((item) => item.id !== f.id))}
                  >
                    {t('إزالة', 'Remove')}
                  </Button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {step === 'review' && (
        <div className="mi-review-root">
          {/* Sticky Top Horizontal Bar */}
          <div className="mi-review-toolbar">
            <div className="mi-summary-bar">
              <Badge tone="info">{`${t('الفئات:', 'Categories:')} ${selectedCounts.cats}`}</Badge>
              <Badge tone="good">{`${t('الأصناف:', 'Products:')} ${selectedCounts.prods}`}</Badge>
              <Badge tone="info">{`${t('الأحجام:', 'Variants:')} ${selectedCounts.vars}`}</Badge>
              <Badge tone="info">{`${t('الإضافات:', 'Modifiers:')} ${selectedCounts.mods}`}</Badge>
              {selectedCounts.warnCount > 0 && (
                <Badge tone="warn">{`${t('تحتاج مراجعة:', 'Warnings:')} ${selectedCounts.warnCount}`}</Badge>
              )}
              {providerUsed && <Badge tone="neutral">{providerUsed}</Badge>}
            </div>

            <div className="mi-review-controls">
              <Select
                label={t('سياسة الأصناف المكررة', 'Duplicate Policy')}
                value={duplicatePolicy}
                onChange={(e) =>
                  setDuplicatePolicy(e.target.value as 'skip' | 'update_existing' | 'create_new')
                }
                options={[
                  { value: 'skip', label: t('تخطي المكرر (الأكثر أماناً)', 'Skip Duplicates (Safest)') },
                  {
                    value: 'update_existing',
                    label: t('تحديث الأسعار للموجود', 'Update Existing Prices'),
                  },
                  { value: 'create_new', label: t('إنشاء أصناف جديدة', 'Always Create New') },
                ]}
              />
              {mode === 'owner' && branches.length > 0 ? (
                <MultiSelect
                  label={t('الفروع المستهدفة', 'Target Branches')}
                  options={branches.map((b) => ({ value: b.id, label: b.name }))}
                  selected={targetBranchIds}
                  onChange={setTargetBranchIds}
                />
              ) : (
                <Badge tone="info">{t('استيراد لفرعك الحالي فقط', 'Current branch only')}</Badge>
              )}
            </div>
          </div>

          {warnings.length > 0 && (
            <Alert tone="warn">
              <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', fontSize: 12.5 }}>
                {warnings.map((w, i) => (
                  <span key={i}>• {w}</span>
                ))}
              </div>
            </Alert>
          )}

          {/* Horizontal Split Landscape Workspace */}
          <div className="mi-review-workspace">
            <aside className="mi-review-sidebar">
              <div className="mi-nav-group">
                <button
                  type="button"
                  className={`mi-nav-btn${reviewTab === 'products' ? ' is-active' : ''}`}
                  onClick={() => setReviewTab('products')}
                >
                  <span>{t('الأصناف والأسعار', 'Products & Prices')}</span>
                  <Badge tone="good">{products.length}</Badge>
                </button>
                <button
                  type="button"
                  className={`mi-nav-btn${reviewTab === 'categories' ? ' is-active' : ''}`}
                  onClick={() => setReviewTab('categories')}
                >
                  <span>{t('الفئات', 'Categories')}</span>
                  <Badge tone="info">{categories.length}</Badge>
                </button>
                <button
                  type="button"
                  className={`mi-nav-btn${reviewTab === 'modifiers' ? ' is-active' : ''}`}
                  onClick={() => setReviewTab('modifiers')}
                >
                  <span>{t('مجموعات الإضافات', 'Modifier Groups')}</span>
                  <Badge tone="info">{modifierGroups.length}</Badge>
                </button>
              </div>

              {reviewTab === 'products' && (
                <>
                  <Input
                    label={t('بحث سريع', 'Quick Search')}
                    placeholder={t('اسم الصنف...', 'Item name...')}
                    value={reviewSearch}
                    onChange={(e) => setReviewSearch(e.target.value)}
                  />
                  <Switch
                    label={t('تحذيرات فقط', 'Warnings only')}
                    checked={onlyWarnings}
                    onChange={setOnlyWarnings}
                  />
                  <div className="mi-cat-filter-list">
                    <div className="ids-muted" style={{ fontSize: 11, fontWeight: 700, paddingInline: 4 }}>
                      {t('تصفية حسب الفئة', 'Filter by Category')}
                    </div>
                    <button
                      type="button"
                      className={`mi-cat-filter-item${reviewCategoryFilter === 'all' ? ' is-active' : ''}`}
                      onClick={() => setReviewCategoryFilter('all')}
                    >
                      <span className="mi-cat-filter-name">{t('كل الفئات', 'All Categories')}</span>
                      <span className="ids-num ids-muted">{products.length}</span>
                    </button>
                    {categories.map((cat) => (
                      <button
                        key={cat.temp_id}
                        type="button"
                        className={`mi-cat-filter-item${reviewCategoryFilter === cat.temp_id ? ' is-active' : ''}`}
                        onClick={() => setReviewCategoryFilter(cat.temp_id)}
                      >
                        <span className="mi-cat-filter-name">{cat.name || cat.temp_id}</span>
                        <span className="ids-num ids-muted">
                          {productCountByCat.counts.get(cat.temp_id) ?? 0}
                        </span>
                      </button>
                    ))}
                    {productCountByCat.uncategorized > 0 && (
                      <button
                        type="button"
                        className={`mi-cat-filter-item${reviewCategoryFilter === '__uncategorized__' ? ' is-active' : ''}`}
                        onClick={() => setReviewCategoryFilter('__uncategorized__')}
                      >
                        <span className="mi-cat-filter-name">{t('بدون فئة', 'Uncategorized')}</span>
                        <span className="ids-num ids-muted">{productCountByCat.uncategorized}</span>
                      </button>
                    )}
                  </div>
                </>
              )}
            </aside>

            <main className="mi-review-main">
              {reviewTab === 'products' && (
                <>
                  <div className="mi-table-scroll">
                    <table className="mi-review-table">
                      <thead>
                        <tr>
                          <th style={{ width: 70 }}>
                            <input
                              type="checkbox"
                              checked={allVisibleProductsSelected}
                              onChange={handleToggleVisibleProducts}
                              aria-label={t('تحديد الكل', 'Select all')}
                            />{' '}
                            {t('نعم', 'Use')}
                          </th>
                          <th style={{ minWidth: 230 }}>{t('اسم الصنف', 'Product Name')}</th>
                          <th style={{ width: 190 }}>{t('الفئة', 'Category')}</th>
                          <th style={{ minWidth: 250 }}>{t('السعر / الأحجام', 'Price / Sizes')}</th>
                          <th style={{ width: 92 }}>{t('باريستا', 'Barista')}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {paginatedReviewProducts.length === 0 ? (
                          <tr>
                            <td colSpan={5} style={{ textAlign: 'center', padding: 24, color: 'var(--ids-muted)' }}>
                              {t('لا توجد أصناف مطابقة للفلتر الحالي.', 'No products match the current filter.')}
                            </td>
                          </tr>
                        ) : (
                          paginatedReviewProducts.map((prod) => {
                            const isExpanded = expandedVariantProductId === prod.id && prod.use_variants;
                            const updateProd = (fn: (p: EditableProduct) => EditableProduct) =>
                              setProducts((prev) => prev.map((p) => (p.id === prod.id ? fn(p) : p)));
                            return (
                              <Fragment key={prod.id}>
                                <tr className={prod.selected ? undefined : 'is-dimmed'}>
                                  <td>
                                    <input
                                      type="checkbox"
                                      checked={prod.selected}
                                      onChange={(e) =>
                                        updateProd((p) => ({ ...p, selected: e.target.checked }))
                                      }
                                      aria-label={prod.name}
                                    />
                                  </td>
                                  <td>
                                    <input
                                      className="mi-inline-input"
                                      value={prod.name}
                                      onChange={(e) =>
                                        updateProd((p) => ({ ...p, name: e.target.value }))
                                      }
                                      placeholder={t('اسم الصنف', 'Product name')}
                                    />
                                    {(prod.existing_product_id || prod.warning) && (
                                      <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', marginTop: 4 }}>
                                        {prod.existing_product_id && (
                                          <Badge tone="warn">{t('موجود مسبقاً', 'Existing')}</Badge>
                                        )}
                                        {prod.warning && <Badge tone="warn">{prod.warning}</Badge>}
                                      </div>
                                    )}
                                  </td>
                                  <td>
                                    <select
                                      className="mi-inline-select"
                                      value={prod.category_temp_id}
                                      onChange={(e) =>
                                        updateProd((p) => ({
                                          ...p,
                                          category_temp_id: e.target.value,
                                        }))
                                      }
                                    >
                                      {categoryOptions.map((opt) => (
                                        <option key={opt.value} value={opt.value}>
                                          {opt.label}
                                        </option>
                                      ))}
                                    </select>
                                  </td>
                                  <td>
                                    {!prod.use_variants ? (
                                      <div className="mi-price-cell">
                                        <input
                                          className="mi-inline-input mi-price-input ids-num"
                                          dir="ltr"
                                          value={prod.price}
                                          onChange={(e) =>
                                            updateProd((p) => ({ ...p, price: e.target.value }))
                                          }
                                          placeholder="0.00"
                                        />
                                        <Button
                                          size="compact"
                                          variant="ghost"
                                          onClick={() => {
                                            updateProd((p) => ({
                                              ...p,
                                              use_variants: true,
                                              variants:
                                                p.variants.length > 0
                                                  ? p.variants
                                                  : [{ size: t('وسط', 'Medium'), price: p.price || '0' }],
                                            }));
                                            setExpandedVariantProductId(prod.id);
                                          }}
                                        >
                                          {t('+ أحجام', '+ Sizes')}
                                        </Button>
                                      </div>
                                    ) : (
                                      <div className="mi-variant-pills">
                                        {prod.variants.map((v, vIdx) => (
                                          <Badge key={vIdx} tone="info">
                                            {`${v.size}: ${v.price}`}
                                          </Badge>
                                        ))}
                                        <Button
                                          size="compact"
                                          variant="secondary"
                                          onClick={() =>
                                            setExpandedVariantProductId(isExpanded ? null : prod.id)
                                          }
                                        >
                                          {isExpanded ? t('إخفاء', 'Hide') : t('تعديل', 'Edit')}
                                        </Button>
                                      </div>
                                    )}
                                  </td>
                                  <td>
                                    <Switch
                                      label=""
                                      checked={prod.requires_barista}
                                      onChange={(v) =>
                                        updateProd((p) => ({ ...p, requires_barista: v }))
                                      }
                                    />
                                  </td>
                                </tr>
                                {isExpanded && (
                                  <tr className="mi-variant-expand-row">
                                    <td colSpan={5}>
                                      <div className="mi-variant-grid-inline">
                                        {prod.variants.map((vr, vIdx) => (
                                          <div key={vIdx} className="mi-variant-chip-editor">
                                            <input
                                              className="mi-inline-input"
                                              style={{ width: 95, minWidth: 80 }}
                                              value={vr.size}
                                              onChange={(e) =>
                                                updateProd((p) => ({
                                                  ...p,
                                                  variants: p.variants.map((x, xi) =>
                                                    xi === vIdx ? { ...x, size: e.target.value } : x,
                                                  ),
                                                }))
                                              }
                                              placeholder={t('الحجم', 'Size')}
                                            />
                                            <input
                                              className="mi-inline-input ids-num"
                                              style={{ width: 78, minWidth: 68 }}
                                              dir="ltr"
                                              value={vr.price}
                                              onChange={(e) =>
                                                updateProd((p) => ({
                                                  ...p,
                                                  variants: p.variants.map((x, xi) =>
                                                    xi === vIdx ? { ...x, price: e.target.value } : x,
                                                  ),
                                                }))
                                              }
                                              placeholder="0.00"
                                            />
                                            <Button
                                              size="compact"
                                              variant="danger"
                                              icon="trash"
                                              aria-label={t('حذف الحجم', 'Remove size')}
                                              onClick={() =>
                                                updateProd((p) => ({
                                                  ...p,
                                                  variants: p.variants.filter((_, xi) => xi !== vIdx),
                                                }))
                                              }
                                            >
                                              ×
                                            </Button>
                                          </div>
                                        ))}
                                        <Button
                                          size="compact"
                                          variant="secondary"
                                          icon="plus"
                                          onClick={() =>
                                            updateProd((p) => ({
                                              ...p,
                                              variants: [...p.variants, { size: '', price: '0' }],
                                            }))
                                          }
                                        >
                                          {t('إضافة حجم', 'Add Size')}
                                        </Button>
                                        <Button
                                          size="compact"
                                          variant="ghost"
                                          onClick={() => {
                                            updateProd((p) => ({ ...p, use_variants: false }));
                                            setExpandedVariantProductId(null);
                                          }}
                                        >
                                          {t('التحويل لسعر واحد', 'Single Price')}
                                        </Button>
                                      </div>
                                    </td>
                                  </tr>
                                )}
                              </Fragment>
                            );
                          })
                        )}
                      </tbody>
                    </table>
                  </div>
                  <Pagination
                    totalItems={filteredReviewProducts.length}
                    page={reviewPage}
                    pageSize={reviewPageSize}
                    pageSizeOptions={[15, 30, 50]}
                    compact
                    onPageChange={setReviewPage}
                    onPageSizeChange={setReviewPageSize}
                  />
                </>
              )}

              {reviewTab === 'categories' && (
                <div className="mi-table-scroll">
                  <table className="mi-review-table">
                    <thead>
                      <tr>
                        <th style={{ width: 70 }}>
                          <input
                            type="checkbox"
                            checked={categories.length > 0 && categories.every((c) => c.selected)}
                            onChange={() => {
                              const allOn = categories.every((c) => c.selected);
                              setCategories((prev) => prev.map((c) => ({ ...c, selected: !allOn })));
                            }}
                          />{' '}
                          {t('نعم', 'Use')}
                        </th>
                        <th>{t('اسم الفئة', 'Category Name')}</th>
                        <th>{t('الاسم بالإنجليزية', 'English Name')}</th>
                        <th style={{ width: 100 }}>{t('الأصناف', 'Items')}</th>
                        <th style={{ width: 170 }}>{t('الحالة', 'Match Status')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {categories.map((cat, idx) => (
                        <tr key={cat.temp_id} className={cat.selected ? undefined : 'is-dimmed'}>
                          <td>
                            <input
                              type="checkbox"
                              checked={cat.selected}
                              onChange={(e) =>
                                setCategories((prev) =>
                                  prev.map((c, i) =>
                                    i === idx ? { ...c, selected: e.target.checked } : c,
                                  ),
                                )
                              }
                            />
                          </td>
                          <td>
                            <input
                              className="mi-inline-input"
                              value={cat.name}
                              onChange={(e) =>
                                setCategories((prev) =>
                                  prev.map((c, i) =>
                                    i === idx ? { ...c, name: e.target.value } : c,
                                  ),
                                )
                              }
                            />
                          </td>
                          <td>
                            <input
                              className="mi-inline-input"
                              dir="ltr"
                              value={cat.name_en}
                              onChange={(e) =>
                                setCategories((prev) =>
                                  prev.map((c, i) =>
                                    i === idx ? { ...c, name_en: e.target.value } : c,
                                  ),
                                )
                              }
                              placeholder={t('اختياري', 'Optional')}
                            />
                          </td>
                          <td className="ids-num">{productCountByCat.counts.get(cat.temp_id) ?? 0}</td>
                          <td>
                            {cat.existing_category_id ? (
                              <Badge tone="good">{t('موجودة — ربط تلقائي', 'Matches Existing')}</Badge>
                            ) : (
                              <Badge tone="info">{t('فئة جديدة', 'New Category')}</Badge>
                            )}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}

              {reviewTab === 'modifiers' && (
                <div className="mi-table-scroll">
                  {modifierGroups.length === 0 ? (
                    <div style={{ padding: 24, textAlign: 'center', color: 'var(--ids-muted)' }}>
                      {t('لم يتم استخراج مجموعات إضافات من هذا المنيو.', 'No modifier groups extracted from this menu.')}
                    </div>
                  ) : (
                    <div className="mi-mod-grid">
                      {modifierGroups.map((grp, gIdx) => (
                        <div key={grp.id} className="mi-product-card">
                          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                            <Switch
                              label={t('استيراد', 'Import')}
                              checked={grp.selected}
                              onChange={(v) =>
                                setModifierGroups((prev) =>
                                  prev.map((g, i) => (i === gIdx ? { ...g, selected: v } : g)),
                                )
                              }
                            />
                            <div style={{ flex: '1 1 140px', minWidth: 0 }}>
                              <input
                                className="mi-inline-input"
                                value={grp.name}
                                onChange={(e) =>
                                  setModifierGroups((prev) =>
                                    prev.map((g, i) =>
                                      i === gIdx ? { ...g, name: e.target.value } : g,
                                    ),
                                  )
                                }
                              />
                            </div>
                            <select
                              className="mi-inline-select"
                              style={{ width: 120 }}
                              value={grp.selection_mode}
                              onChange={(e) =>
                                setModifierGroups((prev) =>
                                  prev.map((g, i) =>
                                    i === gIdx
                                      ? { ...g, selection_mode: e.target.value as 'single' | 'multiple' }
                                      : g,
                                  ),
                                )
                              }
                            >
                              <option value="multiple">{t('متعدد', 'Multiple')}</option>
                              <option value="single">{t('واحد فقط', 'Single')}</option>
                            </select>
                          </div>
                          <div className="mi-variants">
                            {grp.options.map((opt, oIdx) => (
                              <div key={oIdx} className="mi-variant-row">
                                <input
                                  className="mi-inline-input"
                                  value={opt.name}
                                  onChange={(e) =>
                                    setModifierGroups((prev) =>
                                      prev.map((g, i) =>
                                        i === gIdx
                                          ? {
                                              ...g,
                                              options: g.options.map((x, xi) =>
                                                xi === oIdx ? { ...x, name: e.target.value } : x,
                                              ),
                                            }
                                          : g,
                                      ),
                                    )
                                  }
                                />
                                <input
                                  className="mi-inline-input ids-num"
                                  dir="ltr"
                                  value={opt.price}
                                  onChange={(e) =>
                                    setModifierGroups((prev) =>
                                      prev.map((g, i) =>
                                        i === gIdx
                                          ? {
                                              ...g,
                                              options: g.options.map((x, xi) =>
                                                xi === oIdx ? { ...x, price: e.target.value } : x,
                                              ),
                                            }
                                          : g,
                                      ),
                                    )
                                  }
                                />
                                <Button
                                  size="compact"
                                  variant="danger"
                                  icon="trash"
                                  onClick={() =>
                                    setModifierGroups((prev) =>
                                      prev.map((g, i) =>
                                        i === gIdx
                                          ? { ...g, options: g.options.filter((_, xi) => xi !== oIdx) }
                                          : g,
                                      ),
                                    )
                                  }
                                >
                                  ×
                                </Button>
                              </div>
                            ))}
                            <Button
                              size="compact"
                              variant="secondary"
                              icon="plus"
                              onClick={() =>
                                setModifierGroups((prev) =>
                                  prev.map((g, i) =>
                                    i === gIdx
                                      ? { ...g, options: [...g.options, { name: '', price: '0' }] }
                                      : g,
                                  ),
                                )
                              }
                            >
                              {t('إضافة خيار', 'Add Option')}
                            </Button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </main>
          </div>
        </div>
      )}

      {step === 'done' && commitResult && (
        <div className="mi-root">
          <Alert tone="good">
            <strong>
              {t(
                'تم حفظ المنيو المستورد بنجاح داخل قاعدة البيانات!',
                'Imported menu committed atomically!',
              )}
            </strong>
          </Alert>
          <div className="mi-done-grid">
            <div className="mi-done-stat">
              <span>{t('فئات جديدة', 'Categories Created')}</span>
              <strong className="ids-num">{commitResult.categories_created}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('فئات مطابقة مسبقاً', 'Categories Reused')}</span>
              <strong className="ids-num">{commitResult.categories_reused}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('أصناف جديدة', 'Products Created')}</span>
              <strong className="ids-num">{commitResult.products_created}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('أصناف محدّثة', 'Products Updated')}</span>
              <strong className="ids-num">{commitResult.products_updated}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('أصناف تم تخطيها', 'Products Skipped')}</span>
              <strong className="ids-num">{commitResult.products_skipped}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('أحجام محفوظة', 'Variants Saved')}</span>
              <strong className="ids-num">{commitResult.variants_saved}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('مجموعات إضافات جديدة', 'Modifier Groups Created')}</span>
              <strong className="ids-num">{commitResult.modifier_groups_created}</strong>
            </div>
            <div className="mi-done-stat">
              <span>{t('خيارات إضافات جديدة', 'Modifier Options Created')}</span>
              <strong className="ids-num">{commitResult.modifier_options_created}</strong>
            </div>
          </div>
        </div>
      )}
    </Dialog>
  );
}
