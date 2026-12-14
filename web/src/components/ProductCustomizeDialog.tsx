import { useEffect, useMemo, useState } from 'react';
import { Alert, Badge, Button, Dialog, Input } from './iids';
import type { ModifierGroup, PosProduct, PosVariant } from '../lib/api';
import type { SelectedCartModifier } from '../lib/cartSync';
import { useI18n } from '../lib/i18n';

export function getProductModifierGroups(
  product: Pick<PosProduct, 'modifier_group_ids'>,
  allGroups: ModifierGroup[],
): ModifierGroup[] {
  const attached = new Set(product.modifier_group_ids ?? []);
  if (attached.size === 0 || allGroups.length === 0) return [];
  return allGroups.filter(
    (g) => g.is_active && attached.has(g.id) && g.options.some((o) => o.is_active),
  );
}

export function productHasRequiredModifiers(
  product: Pick<PosProduct, 'modifier_group_ids'>,
  allGroups: ModifierGroup[],
): boolean {
  return getProductModifierGroups(product, allGroups).some((g) => g.is_required);
}

export function buildCartLineKey(
  productId: number,
  variantId: number | null,
  modifierIds: number[],
): string {
  const sorted = [...new Set(modifierIds)].sort((a, b) => a - b);
  return `${productId}:${variantId ?? 'base'}:${sorted.length > 0 ? sorted.join(',') : 'plain'}`;
}

export interface ProductCustomizeDialogProps {
  open: boolean;
  product: PosProduct | null;
  modifierGroups: ModifierGroup[];
  initialVariantId: number | null;
  initialModifierIds: number[];
  initialNotes?: string;
  currencySymbol: string;
  enforceStockLimits: boolean;
  mode: 'add' | 'edit';
  onClose: () => void;
  onConfirm: (variant: PosVariant | null, modifiers: SelectedCartModifier[], notes: string) => void;
}

export function ProductCustomizeDialog({
  open,
  product,
  modifierGroups,
  initialVariantId,
  initialModifierIds,
  initialNotes = '',
  currencySymbol,
  enforceStockLimits,
  mode,
  onClose,
  onConfirm,
}: ProductCustomizeDialogProps) {
  const { t } = useI18n();
  const [selectedVariantId, setSelectedVariantId] = useState<number | null>(initialVariantId);
  const [selectedIdsByGroup, setSelectedIdsByGroup] = useState<Record<number, number[]>>({});
  const [notes, setNotes] = useState(initialNotes);
  const [validationError, setValidationError] = useState<string | null>(null);

  const attachedGroups = useMemo(
    () => (product ? getProductModifierGroups(product, modifierGroups) : []),
    [product, modifierGroups],
  );

  useEffect(() => {
    if (!open || !product) return;
    const defaultVariant =
      (initialVariantId != null
        ? product.variants.find((v) => v.id === initialVariantId)
        : null) ??
      product.variants.find((v) => {
        const eff = v.available_servings ?? v.stock_qty;
        return (
          v.is_available &&
          (!enforceStockLimits || !product.track_inventory || eff === null || eff > 0)
        );
      }) ??
      product.variants[0] ??
      null;

    setSelectedVariantId(defaultVariant ? defaultVariant.id : null);
    setNotes(initialNotes);
    setValidationError(null);

    const wanted = new Set(initialModifierIds);
    const map: Record<number, number[]> = {};
    for (const grp of getProductModifierGroups(product, modifierGroups)) {
      const picked = grp.options.filter((o) => o.is_active && wanted.has(o.id)).map((o) => o.id);
      map[grp.id] = grp.selection_mode === 'single' ? picked.slice(0, 1) : picked;
    }
    setSelectedIdsByGroup(map);
  }, [open, product, initialVariantId, initialModifierIds, initialNotes, modifierGroups, enforceStockLimits]);

  const activeVariant = useMemo(() => {
    if (!product) return null;
    return product.variants.find((v) => v.id === selectedVariantId) ?? product.variants[0] ?? null;
  }, [product, selectedVariantId]);

  const selectedModifiers = useMemo<SelectedCartModifier[]>(() => {
    const out: SelectedCartModifier[] = [];
    for (const grp of attachedGroups) {
      const ids = selectedIdsByGroup[grp.id] ?? [];
      for (const opt of grp.options) {
        if (opt.is_active && ids.includes(opt.id)) {
          out.push({
            id: opt.id,
            name: opt.name,
            price: Number(opt.price) || 0,
          });
        }
      }
    }
    return out;
  }, [attachedGroups, selectedIdsByGroup]);

  const basePrice = Number(activeVariant ? activeVariant.price : product?.base_price ?? 0) || 0;
  const modifiersSum = selectedModifiers.reduce((acc, m) => acc + m.price, 0);
  const unitTotal = Math.round((basePrice + modifiersSum + Number.EPSILON) * 100) / 100;

  function toggleOption(group: ModifierGroup, optionId: number) {
    setValidationError(null);
    setSelectedIdsByGroup((prev) => {
      const current = prev[group.id] ?? [];
      const exists = current.includes(optionId);
      if (group.selection_mode === 'single') {
        if (exists) {
          return group.is_required ? prev : { ...prev, [group.id]: [] };
        }
        return { ...prev, [group.id]: [optionId] };
      }
      if (exists) {
        return { ...prev, [group.id]: current.filter((id) => id !== optionId) };
      }
      if (group.max_selections != null && group.max_selections > 0 && current.length >= group.max_selections) {
        setValidationError(
          t(
            `الحد الأقصى في "${group.name}" هو ${group.max_selections} اختيارات فقط`,
            `Maximum ${group.max_selections} selections allowed in "${group.name}"`,
          ),
        );
        return prev;
      }
      return { ...prev, [group.id]: [...current, optionId] };
    });
  }

  function handleSubmit() {
    if (!product) return;
    if (activeVariant && !activeVariant.is_available) {
      setValidationError(t('هذا الحجم غير متاح حالياً', 'Selected size is unavailable'));
      return;
    }
    const effStock = activeVariant ? (activeVariant.available_servings ?? activeVariant.stock_qty) : null;
    if (enforceStockLimits && product.track_inventory && effStock !== null && effStock <= 0) {
      setValidationError(t('هذا الحجم نفد من المخزون', 'Selected size is out of stock'));
      return;
    }
    for (const grp of attachedGroups) {
      if (grp.is_required && (selectedIdsByGroup[grp.id]?.length ?? 0) === 0) {
        setValidationError(
          t(`يرجى اختيار إضافة مطلوبة من "${grp.name}"`, `Please select a required option in "${grp.name}"`),
        );
        return;
      }
    }
    onConfirm(activeVariant, selectedModifiers, notes);
  }

  const showVariants = Boolean(product && (product.use_variants || product.variants.length > 1));

  return (
    <Dialog
      open={open && Boolean(product)}
      onClose={onClose}
      size="lg"
      title={
        product
          ? mode === 'edit'
            ? t(`تعديل اختيارات: ${product.name}`, `Customize: ${product.name}`)
            : product.name
          : ''
      }
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t('إلغاء', 'Cancel')}
          </Button>
          <Button variant="primary" icon="check" onClick={handleSubmit}>
            {mode === 'edit' ? t('حفظ الاختيارات', 'Save Options') : t('إضافة للطلب', 'Add to Order')} ·{' '}
            <span className="ids-num">
              {unitTotal.toFixed(2)} {currencySymbol}
            </span>
          </Button>
        </>
      }
    >
      {product && (
        <div style={{ display: 'grid', gap: 14 }}>
          {validationError && <Alert tone="warn">{validationError}</Alert>}

          {showVariants && (
            <div style={{ display: 'grid', gap: 8 }}>
              <div style={{ fontWeight: 700, fontSize: 13 }}>
                {t('اختر الحجم / النوع', 'Choose Size / Variant')}
              </div>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                {product.variants.map((v) => {
                  const eff = v.available_servings ?? v.stock_qty;
                  const empty = enforceStockLimits && product.track_inventory && eff !== null && eff <= 0;
                  const disabled = !v.is_available || empty;
                  const selected = activeVariant?.id === v.id;
                  return (
                    <button
                      key={v.id}
                      type="button"
                      disabled={disabled}
                      onClick={() => {
                        setValidationError(null);
                        setSelectedVariantId(v.id);
                      }}
                      style={{
                        padding: '9px 14px',
                        borderRadius: 10,
                        border: selected
                          ? '1.5px solid var(--ids-accent)'
                          : '1px solid var(--ids-border-strong)',
                        background: selected ? 'var(--ids-accent-soft, rgba(200,161,125,0.16))' : 'var(--ids-surface-2)',
                        color: 'var(--ids-text)',
                        cursor: disabled ? 'not-allowed' : 'pointer',
                        opacity: disabled ? 0.45 : 1,
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 8,
                        fontWeight: selected ? 700 : 500,
                      }}
                    >
                      <span>{v.size}</span>
                      <span className="ids-num ids-muted">
                        {Number(v.price).toFixed(2)} {currencySymbol}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {attachedGroups.map((grp) => {
            const chosen = selectedIdsByGroup[grp.id] ?? [];
            const activeOptions = grp.options.filter((o) => o.is_active);
            return (
              <div
                key={grp.id}
                style={{
                  border: '1px solid var(--ids-border)',
                  borderRadius: 12,
                  padding: '10px 12px',
                  display: 'grid',
                  gap: 8,
                }}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <span style={{ fontWeight: 700, fontSize: 13.5 }}>{grp.name}</span>
                  <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                    <Badge tone={grp.is_required ? 'warn' : 'info'}>
                      {grp.is_required ? t('إجباري', 'Required') : t('اختياري', 'Optional')}
                    </Badge>
                    <Badge tone="neutral">
                      {grp.selection_mode === 'single'
                        ? t('اختيار واحد', 'Single')
                        : grp.max_selections != null && grp.max_selections > 0
                          ? t(`حتى ${grp.max_selections}`, `Up to ${grp.max_selections}`)
                          : t('اختيار متعدد', 'Multiple')}
                    </Badge>
                  </div>
                </div>

                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                  {activeOptions.map((opt) => {
                    const isPicked = chosen.includes(opt.id);
                    const optPrice = Number(opt.price) || 0;
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        onClick={() => toggleOption(grp, opt.id)}
                        style={{
                          padding: '8px 12px',
                          borderRadius: 10,
                          border: isPicked
                            ? '1.5px solid var(--ids-accent)'
                            : '1px solid var(--ids-border-strong)',
                          background: isPicked
                            ? 'var(--ids-accent-soft, rgba(200,161,125,0.16))'
                            : 'var(--ids-surface-2)',
                          color: 'var(--ids-text)',
                          cursor: 'pointer',
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 8,
                          fontSize: 13,
                          fontWeight: isPicked ? 700 : 500,
                        }}
                      >
                        <span>{isPicked ? '✓ ' : '+ '}{opt.name}</span>
                        <span className="ids-num ids-muted" style={{ fontSize: 11.5 }}>
                          {optPrice > 0 ? `+${optPrice.toFixed(2)}` : t('مجاناً', 'Free')}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}

          <Input
            label={t('ملاحظة الصنف للمطبخ / الباريستا (اختياري)', 'Item Note (Optional)')}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder={t('مثال: بدون سكر، زيادة نعناع...', 'e.g. No sugar, extra mint...')}
          />
        </div>
      )}
    </Dialog>
  );
}
