import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Alert, Badge, Button, Icon, Input, Surface, useToast } from '../components/iids';
import {
  apiClient,
  ApiError,
  type FloorTableSummary,
  type OrderDetail,
  type PosCatalogPayload,
  type PosProduct,
  type PosVariant,
} from '../lib/api';
import { reconcileCartWithCatalog, type SelectedCartModifier } from '../lib/cartSync';
import {
  buildCartLineKey,
  getProductModifierGroups,
  ProductCustomizeDialog,
  productHasRequiredModifiers,
} from '../components/ProductCustomizeDialog';
import { useI18n } from '../lib/i18n';

interface EditorCartLine {
  lineId: string;
  productId: number;
  variantId: number | null;
  productName: string;
  variantSize: string | null;
  baseUnitPrice: number;
  unitPrice: number;
  modifiers: SelectedCartModifier[];
  quantity: number;
  notes: string;
}

function round2(n: number): number {
  return Math.round((n + Number.EPSILON) * 100) / 100;
}

export interface WaiterOrderEditorViewProps {
  mode: 'create' | 'edit';
  branchId: number;
  catalog: PosCatalogPayload;
  tables: FloorTableSummary[];
  initialTableId: number | null;
  editingOrder?: OrderDetail | null;
  onCancel: () => void;
  onSaved: (order: OrderDetail) => void;
}

function moneyFmt(val: number | string): string {
  const num = typeof val === 'string' ? Number(val) : val;
  if (!Number.isFinite(num)) return '0.00';
  return num.toLocaleString('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
}

export function WaiterOrderEditorView({
  mode,
  branchId,
  catalog,
  tables,
  initialTableId,
  editingOrder,
  onCancel,
  onSaved,
}: WaiterOrderEditorViewProps) {
  const { isAr, t } = useI18n();
  const { pushToast } = useToast();

  const [selectedTableId, setSelectedTableId] = useState<number | null>(() => {
    if (mode === 'edit' && editingOrder) {
      return editingOrder.table_id ?? initialTableId;
    }
    return initialTableId;
  });

  const [cart, setCart] = useState<EditorCartLine[]>(() => {
    if (mode === 'edit' && editingOrder) {
      return editingOrder.items.map((it, idx) => {
        const modifiers: SelectedCartModifier[] = (it.modifiers ?? [])
          .map((m) => ({
            id: m.modifier_option_id ?? 0,
            name: m.modifier_name,
            price: Number(m.price) || 0,
          }))
          .filter((m) => m.id > 0);
        const unitPrice = Number(it.price) || 0;
        const modSum = modifiers.reduce((s, m) => s + m.price, 0);
        return {
          lineId: `${buildCartLineKey(it.product_id, it.product_variant_id, modifiers.map((m) => m.id))}#${it.id}-${idx}`,
          productId: it.product_id,
          variantId: it.product_variant_id,
          productName: it.product_name,
          variantSize: it.variant_size,
          baseUnitPrice: Math.max(0, round2(unitPrice - modSum)),
          unitPrice,
          modifiers,
          quantity: it.quantity,
          notes: it.notes ?? '',
        };
      });
    }
    return [];
  });

  const [customizeDialogState, setCustomizeDialogState] = useState<{
    product: PosProduct;
    initialVariantId: number | null;
    initialModifierIds: number[];
    initialNotes: string;
    replaceLineId?: string;
  } | null>(null);

  const [orderNotes, setOrderNotes] = useState(() =>
    mode === 'edit' && editingOrder ? (editingOrder.notes ?? '') : '',
  );
  const [search, setSearch] = useState('');
  const [selectedCategoryId, setSelectedCategoryId] = useState<number | 'all'>('all');
  const [submitting, setSubmitting] = useState(false);

  const currencySymbol = catalog.config.currency_symbol || 'ج.م';

  useEffect(() => {
    setCart((prev) => {
      const res = reconcileCartWithCatalog(
        prev,
        catalog.products,
        catalog.modifier_groups ?? [],
      );
      if (!res.changed) return prev;
      if (res.priceChangedCount > 0 || res.removedCount > 0) {
        pushToast(
          t(
            'تم تحديث أسعار أو توفر بعض أصناف السلة تلقائياً',
            'Cart item prices or availability updated automatically',
          ),
          'warn',
        );
      }
      return res.nextLines;
    });
  }, [catalog.products, catalog.modifier_groups, pushToast, t]);

  const eligibleTables = useMemo(
    () =>
      tables.filter(
        (tb) => tb.status !== 'reserved' || (mode === 'edit' && editingOrder?.table_id === tb.id),
      ),
    [tables, mode, editingOrder],
  );

  const filteredProducts = useMemo(() => {
    const q = search.trim().toLowerCase();
    return catalog.products.filter((prod) => {
      if (selectedCategoryId !== 'all' && prod.category_id !== selectedCategoryId) return false;
      if (!q) return true;
      return (
        prod.name.toLowerCase().includes(q) ||
        (prod.category ?? '').toLowerCase().includes(q)
      );
    });
  }, [catalog.products, selectedCategoryId, search]);

  const subtotal = useMemo(
    () => cart.reduce((sum, line) => sum + line.unitPrice * line.quantity, 0),
    [cart],
  );

  function upsertConfiguredLine(
    prod: PosProduct,
    variant: PosVariant | null,
    modifiers: SelectedCartModifier[],
    noteText: string,
    replaceLineId?: string,
  ) {
    const vid = variant?.id ?? null;
    const size = variant?.size ?? null;
    const baseUnitPrice = Number(variant?.price ?? prod.base_price) || 0;
    const modSum = modifiers.reduce((s, m) => s + (Number(m.price) || 0), 0);
    const unitPrice = round2(baseUnitPrice + modSum);
    const configSig = buildCartLineKey(prod.id, vid, modifiers.map((m) => m.id));

    setCart((prev) => {
      if (replaceLineId) {
        return prev.map((l) =>
          l.lineId === replaceLineId
            ? {
                ...l,
                variantId: vid,
                variantSize: size,
                baseUnitPrice,
                unitPrice,
                modifiers,
                notes: noteText,
              }
            : l,
        );
      }
      const existingIdx = prev.findIndex(
        (l) =>
          buildCartLineKey(l.productId, l.variantId, l.modifiers.map((m) => m.id)) === configSig &&
          l.notes.trim() === noteText.trim(),
      );
      if (existingIdx >= 0) {
        return prev.map((l, idx) =>
          idx === existingIdx ? { ...l, quantity: l.quantity + 1 } : l,
        );
      }
      return [
        ...prev,
        {
          lineId: `${configSig}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          productId: prod.id,
          variantId: vid,
          productName: prod.name,
          variantSize: size,
          baseUnitPrice,
          unitPrice,
          modifiers,
          quantity: 1,
          notes: noteText,
        },
      ];
    });
  }

  function addLine(prod: PosProduct, variant: PosVariant | null) {
    const groups = catalog.modifier_groups ?? [];
    if (productHasRequiredModifiers(prod, groups)) {
      setCustomizeDialogState({
        product: prod,
        initialVariantId: variant ? variant.id : null,
        initialModifierIds: [],
        initialNotes: '',
      });
      return;
    }
    upsertConfiguredLine(prod, variant, [], '');
  }

  function updateQty(lineId: string, delta: number) {
    setCart((prev) =>
      prev
        .map((line) =>
          line.lineId === lineId ? { ...line, quantity: line.quantity + delta } : line,
        )
        .filter((line) => line.quantity > 0),
    );
  }

  function removeLine(lineId: string) {
    setCart((prev) => prev.filter((l) => l.lineId !== lineId));
  }

  function updateLineNote(lineId: string, notes: string) {
    setCart((prev) => prev.map((l) => (l.lineId === lineId ? { ...l, notes } : l)));
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (cart.length === 0) {
      pushToast(t('أضف صنفاً واحداً على الأقل للطلب', 'Add at least one item'), 'warn');
      return;
    }
    const isDineIn = mode === 'create' || editingOrder?.order_type === 'dine_in';
    if (isDineIn && !selectedTableId) {
      pushToast(t('اختر طاولة صالحة للطلب', 'Select an eligible table'), 'warn');
      return;
    }

    setSubmitting(true);
    try {
      const itemPayload = cart.map((l) => ({
        product_id: l.productId,
        variant_id: l.variantId,
        quantity: l.quantity,
        notes: l.notes.trim() || undefined,
        modifier_option_ids: l.modifiers.map((m) => m.id).filter((id) => id > 0),
      }));

      let savedOrder: OrderDetail;
      if (mode === 'edit' && editingOrder) {
        savedOrder = await apiClient.editPosOrder(editingOrder.id, {
          branch_id: branchId,
          table_id: editingOrder.order_type === 'dine_in' ? selectedTableId : null,
          notes: orderNotes.trim() || undefined,
          items: itemPayload,
        });
        pushToast(
          t(
            `تم حفظ تعديلات الطلب #${savedOrder.daily_order_number ?? savedOrder.id}`,
            `Saved updates to Order #${savedOrder.daily_order_number ?? savedOrder.id}`,
          ),
          'good',
        );
      } else {
        savedOrder = await apiClient.createPosOrder({
          branch_id: branchId,
          order_type: 'dine_in',
          table_id: selectedTableId,
          notes: orderNotes.trim() || undefined,
          items: itemPayload,
        });
        pushToast(
          t(
            `تم إرسال الطلب #${savedOrder.daily_order_number ?? savedOrder.id} للباريستا`,
            `Order #${savedOrder.daily_order_number ?? savedOrder.id} sent to Barista`,
          ),
          'good',
        );
      }
      onSaved(savedOrder);
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر حفظ الطلب', 'Failed to save order'),
        'bad',
      );
    } finally {
      setSubmitting(false);
    }
  }

  const activeTable = tables.find((tb) => tb.id === selectedTableId);

  return (
    <form onSubmit={(e) => void handleSubmit(e)} style={{ display: 'grid', gap: 16 }}>
      <div className="ids-page-head">
        <div style={{ display: 'flex', gap: 12, alignItems: 'center', flexWrap: 'wrap' }}>
          <Button type="button" variant="secondary" size="touch" icon="arrow" onClick={onCancel}>
            {t('رجوع', 'Back')}
          </Button>
          <div>
            <div className="ids-eyebrow">
              {mode === 'edit'
                ? t('تعديل طلب قائم · صفحة كاملة', 'EDIT ORDER · FULL PAGE')
                : t('إنشاء طلب طاولة · صفحة كاملة', 'NEW TABLE ORDER · FULL PAGE')}
            </div>
            <h1 style={{ margin: 0 }}>
              {mode === 'edit' && editingOrder
                ? t(
                    `تعديل الطلب #${editingOrder.daily_order_number ?? editingOrder.id}`,
                    `Edit Order #${editingOrder.daily_order_number ?? editingOrder.id}`,
                  )
                : activeTable
                  ? t(`طلب جديد · طاولة ${activeTable.number}`, `New Order · Table ${activeTable.number}`)
                  : t('طلب طاولة جديد', 'New Table Order')}
            </h1>
          </div>
        </div>

        {(mode === 'create' || editingOrder?.order_type === 'dine_in') && (
          <div style={{ minWidth: 230 }}>
            <label style={{ display: 'grid', gap: 4, fontSize: 12 }}>
              <span className="ids-muted">{t('الطاولة المحددة', 'Assigned Table')}</span>
              <select
                className="ids-select-el"
                value={selectedTableId ?? ''}
                onChange={(e) => setSelectedTableId(e.target.value ? Number(e.target.value) : null)}
                style={{ minHeight: 44, fontSize: 14, fontWeight: 600 }}
              >
                <option value="">{t('اختر الطاولة...', 'Select table...')}</option>
                {eligibleTables.map((tb) => (
                  <option key={tb.id} value={tb.id}>
                    {t(`طاولة ${tb.number}`, `Table ${tb.number}`)} · {tb.capacity} {t('مقاعد', 'seats')} (
                    {tb.status === 'available'
                      ? t('متاحة', 'Available')
                      : tb.status === 'occupied'
                        ? t('مشغولة', 'Occupied')
                        : t('محجوزة', 'Reserved')}
                    )
                  </option>
                ))}
              </select>
            </label>
          </div>
        )}
      </div>

      <div className="ops-order-editor-grid">
        <Surface
          title={t('قائمة الأصناف والأحجام', 'Menu & Sizes')}
          subtitle={t('اضغط على الصنف أو الحجم لإضافته مباشرة إلى الطلب', 'Tap any item or size pill to add to ticket')}
        >
          <div style={{ display: 'grid', gap: 12 }}>
            <Input
              label={t('بحث سريع في القائمة', 'Search Menu')}
              leadingIcon="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t('اكتب اسم الصنف أو المشروب...', 'Type item name...')}
            />

            <div className="ids-tabs">
              <Button
                type="button"
                size="touch"
                variant={selectedCategoryId === 'all' ? 'primary' : 'secondary'}
                onClick={() => setSelectedCategoryId('all')}
              >
                {t('الكل', 'All')}
              </Button>
              {catalog.categories.map((cat) => (
                <Button
                  key={cat.id}
                  type="button"
                  size="touch"
                  variant={selectedCategoryId === cat.id ? 'primary' : 'secondary'}
                  onClick={() => setSelectedCategoryId(cat.id)}
                >
                  {isAr ? cat.name_ar || cat.name : cat.name_en || cat.name}
                </Button>
              ))}
            </div>

            {filteredProducts.length === 0 ? (
              <Alert tone="info">{t('لا توجد أصناف مطابقة للبحث.', 'No matching menu items.')}</Alert>
            ) : (
              <div className="ops-menu-grid">
                {filteredProducts.map((prod) => {
                  const isUnavailable = prod.is_available === false;
                  const variants = prod.variants.filter((v) => v.is_available);
                  const singleMode = variants.length <= 1;
                  const firstVariant = variants[0] ?? null;

                  return (
                    <div
                      key={prod.id}
                      className={isUnavailable ? 'ops-menu-card is-unavailable' : 'ops-menu-card'}
                    >
                      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8, alignItems: 'flex-start' }}>
                        <strong style={{ fontSize: 15 }}>{prod.name}</strong>
                        <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
                          {isUnavailable && (
                            <Badge tone="bad">{t('غير متاح', 'Unavailable')}</Badge>
                          )}
                          {prod.category && (
                            <Badge tone="neutral">{prod.category}</Badge>
                          )}
                        </div>
                      </div>

                      {singleMode ? (
                        <Button
                          type="button"
                          variant="secondary"
                          size="touch"
                          fullWidth
                          icon="plus"
                          disabled={isUnavailable || (prod.variants.length > 0 && variants.length === 0)}
                          onClick={() => addLine(prod, firstVariant)}
                        >
                          <span className="ids-num">
                            {moneyFmt(firstVariant?.price ?? prod.base_price)} {currencySymbol}
                          </span>
                          {firstVariant && firstVariant.size !== 'قياسي' ? ` · ${firstVariant.size}` : ''}
                        </Button>
                      ) : (
                        <div className="ops-variant-pills">
                          {variants.map((v) => (
                            <Button
                              key={v.id}
                              type="button"
                              variant="secondary"
                              size="touch"
                              disabled={isUnavailable}
                              onClick={() => addLine(prod, v)}
                            >
                              <span>{v.size}</span>
                              <strong className="ids-num" style={{ color: 'var(--ids-accent)' }}>
                                {moneyFmt(v.price)} {currencySymbol}
                              </strong>
                            </Button>
                          ))}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </Surface>

        <div className="ops-detail-panel">
          <Surface
            title={t(`تذكرة الطلب (${cart.length} بنود)`, `Order Ticket (${cart.length} lines)`)}
            subtitle={
              activeTable
                ? t(`طاولة ${activeTable.number}`, `Table ${activeTable.number}`)
                : t('طلب محلي', 'Branch Order')
            }
          >
            <div style={{ display: 'grid', gap: 12 }}>
              {cart.length === 0 ? (
                <div className="ids-table-state" style={{ paddingBlock: 28 }}>
                  <Icon name="bag" size={28} />
                  <div>{t('لم تتم إضافة أصناف بعد. اضغط على أي صنف من القائمة.', 'No items yet. Tap menu items to add.')}</div>
                </div>
              ) : (
                <div style={{ display: 'grid', gap: 10, maxHeight: '48vh', overflowY: 'auto' }}>
                  {cart.map((line) => {
                    const matchedProd = catalog.products.find((p) => p.id === line.productId);
                    const lineGroups = matchedProd
                      ? getProductModifierGroups(matchedProd, catalog.modifier_groups ?? [])
                      : [];
                    return (
                    <div key={line.lineId} className="ops-cart-line">
                      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 8 }}>
                        <div style={{ minWidth: 0 }}>
                          <strong style={{ fontSize: 14 }}>{line.productName}</strong>
                          {line.variantSize && line.variantSize !== 'قياسي' && (
                            <span className="ids-muted" style={{ fontSize: 12 }}> ({line.variantSize})</span>
                          )}
                          {line.modifiers.length > 0 && (
                            <div style={{ fontSize: 11.5, color: 'var(--ids-accent)', marginTop: 2 }}>
                              {line.modifiers.map((m) => `+ ${m.name}`).join(' · ')}
                            </div>
                          )}
                          <div className="ids-muted ids-num" style={{ fontSize: 12 }}>
                            {moneyFmt(line.unitPrice)} × {line.quantity} ={' '}
                            <strong style={{ color: 'var(--ids-text)' }}>
                              {moneyFmt(line.unitPrice * line.quantity)} {currencySymbol}
                            </strong>
                          </div>
                        </div>

                        <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
                          {matchedProd && (lineGroups.length > 0 || matchedProd.variants.length > 1) && (
                            <Button
                              type="button"
                              variant="secondary"
                              size="compact"
                              onClick={() =>
                                setCustomizeDialogState({
                                  product: matchedProd,
                                  initialVariantId: line.variantId,
                                  initialModifierIds: line.modifiers.map((m) => m.id),
                                  initialNotes: line.notes,
                                  replaceLineId: line.lineId,
                                })
                              }
                            >
                              {line.modifiers.length > 0
                                ? t(`إضافات (${line.modifiers.length})`, `Add-ons (${line.modifiers.length})`)
                                : t('+ إضافات', '+ Add-ons')}
                            </Button>
                          )}
                          <Button
                            type="button"
                            variant="secondary"
                            size="compact"
                            icon="minus"
                            onClick={() => updateQty(line.lineId, -1)}
                            aria-label={t('إنقاص الكمية', 'Decrease')}
                          >
                            {''}
                          </Button>
                          <strong className="ids-num" style={{ minWidth: 24, textAlign: 'center' }}>
                            {line.quantity}
                          </strong>
                          <Button
                            type="button"
                            variant="secondary"
                            size="compact"
                            icon="plus"
                            onClick={() => updateQty(line.lineId, 1)}
                            aria-label={t('زيادة الكمية', 'Increase')}
                          >
                            {''}
                          </Button>
                          <Button
                            type="button"
                            variant="danger"
                            size="compact"
                            icon="trash"
                            onClick={() => removeLine(line.lineId)}
                            aria-label={t('حذف', 'Remove')}
                          >
                            {''}
                          </Button>
                        </div>
                      </div>

                      <input
                        className="ids-input"
                        style={{ height: 34, fontSize: 12 }}
                        placeholder={t('ملاحظة للباريستا على هذا الصنف (مثلاً: بدون سكر، لبن شوفان...)', 'Barista note for this item...')}
                        value={line.notes}
                        onChange={(e) => updateLineNote(line.lineId, e.target.value)}
                      />
                    </div>
                    );
                  })}
                </div>
              )}

              <label style={{ display: 'grid', gap: 4, fontSize: 12 }}>
                <span className="ids-muted">{t('ملاحظات عامة للطلب بالكامل (للبـاريستا)', 'Whole-order Barista notes')}</span>
                <textarea
                  className="ids-input"
                  rows={2}
                  style={{ height: 'auto', paddingBlock: 8, fontSize: 13 }}
                  placeholder={t('أضف أي تعليمات تخص الطلب بأكمله...', 'Optional instructions for the whole ticket...')}
                  value={orderNotes}
                  onChange={(e) => setOrderNotes(e.target.value)}
                />
              </label>

              <div className="ids-kv-row" style={{ fontSize: 17, fontWeight: 750, paddingTop: 8, borderTop: '1px solid var(--ids-border)' }}>
                <span>{t('إجمالي الطلب', 'Order Total')}</span>
                <span className="ids-num">
                  {moneyFmt(subtotal)} {currencySymbol}
                </span>
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                <Button type="button" variant="secondary" size="touch" disabled={submitting} onClick={onCancel}>
                  {t('إلغاء', 'Cancel')}
                </Button>
                <Button
                  type="submit"
                  variant="primary"
                  size="touch"
                  icon="send"
                  loading={submitting}
                  disabled={cart.length === 0}
                >
                  {mode === 'edit'
                    ? t('حفظ التعديلات', 'Save Changes')
                    : t('إرسال للباريستا', 'Send to Barista')}
                </Button>
              </div>
            </div>
          </Surface>
        </div>
      </div>
      <ProductCustomizeDialog
        open={Boolean(customizeDialogState)}
        product={customizeDialogState?.product ?? null}
        modifierGroups={catalog.modifier_groups ?? []}
        initialVariantId={customizeDialogState?.initialVariantId ?? null}
        initialModifierIds={customizeDialogState?.initialModifierIds ?? []}
        initialNotes={customizeDialogState?.initialNotes ?? ''}
        currencySymbol={currencySymbol}
        enforceStockLimits={
          (catalog.config.inventory_enabled ?? true) &&
          !(catalog.config.allow_negative_stock ?? false)
        }
        mode={customizeDialogState?.replaceLineId ? 'edit' : 'add'}
        onClose={() => setCustomizeDialogState(null)}
        onConfirm={(variant, modifiers, notesText) => {
          if (!customizeDialogState) return;
          upsertConfiguredLine(
            customizeDialogState.product,
            variant,
            modifiers,
            notesText,
            customizeDialogState.replaceLineId,
          );
          setCustomizeDialogState(null);
        }}
      />
    </form>
  );
}
