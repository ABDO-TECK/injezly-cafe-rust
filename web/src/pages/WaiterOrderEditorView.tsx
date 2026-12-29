import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Alert, Badge, Button, Dialog, Icon, Input, Pagination, useToast } from '../components/iids';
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
  const [menuPage, setMenuPage] = useState(1);
  const [menuPageSize, setMenuPageSize] = useState(12);
  const [expandedNotes, setExpandedNotes] = useState<Record<string, boolean>>({});
  const [mobilePane, setMobilePane] = useState<'menu' | 'ticket'>('menu');
  const [submitting, setSubmitting] = useState(false);

  // Interactive Table Picker Dialog state
  const [tablePickerOpen, setTablePickerOpen] = useState(false);
  const [tableSearch, setTableSearch] = useState('');
  const [tableAreaFilter, setTableAreaFilter] = useState('all');

  const currencySymbol = catalog.config.currency_symbol || 'ج.م';
  const requiresTable = mode === 'create' || editingOrder?.order_type === 'dine_in';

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

  const tableAreas = useMemo(() => {
    const set = new Set<string>();
    eligibleTables.forEach((tb) => {
      if (tb.location?.trim()) set.add(tb.location.trim());
    });
    return Array.from(set);
  }, [eligibleTables]);

  const filteredTables = useMemo(() => {
    const q = tableSearch.trim().toLowerCase();
    return eligibleTables.filter((tb) => {
      if (tableAreaFilter !== 'all' && (tb.location?.trim() || '') !== tableAreaFilter) {
        return false;
      }
      if (!q) return true;
      return (
        String(tb.number).includes(q) ||
        (tb.location ?? '').toLowerCase().includes(q) ||
        String(tb.capacity).includes(q)
      );
    });
  }, [eligibleTables, tableAreaFilter, tableSearch]);

  const categoryCounts = useMemo(() => {
    const map = new Map<number, number>();
    for (const p of catalog.products) {
      if (p.category_id != null) {
        map.set(p.category_id, (map.get(p.category_id) ?? 0) + 1);
      }
    }
    return map;
  }, [catalog.products]);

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

  useEffect(() => {
    setMenuPage(1);
  }, [search, selectedCategoryId]);

  const paginatedProducts = useMemo(() => {
    const start = (menuPage - 1) * menuPageSize;
    return filteredProducts.slice(start, start + menuPageSize);
  }, [filteredProducts, menuPage, menuPageSize]);

  const productQtyMap = useMemo(() => {
    const map = new Map<number, number>();
    for (const line of cart) {
      map.set(line.productId, (map.get(line.productId) ?? 0) + line.quantity);
    }
    return map;
  }, [cart]);

  const totalUnits = useMemo(
    () => cart.reduce((sum, line) => sum + line.quantity, 0),
    [cart],
  );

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
    if (requiresTable && !selectedTableId) {
      pushToast(t('اختر طاولة صالحة للطلب', 'Select an eligible table'), 'warn');
      setTablePickerOpen(true);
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
    <form className="wo-root" onSubmit={(e) => void handleSubmit(e)}>
      {/* Top Bar */}
      <header className="wo-topbar">
        <div className="wo-topbar-start">
          <Button type="button" variant="secondary" size="compact" icon="arrow" onClick={onCancel}>
            {t('رجوع', 'Back')}
          </Button>
          <div className="wo-title-group">
            <div className="wo-title-row">
              <h1>
                {mode === 'edit' && editingOrder
                  ? t(
                      `تعديل الطلب #${editingOrder.daily_order_number ?? editingOrder.id}`,
                      `Edit Order #${editingOrder.daily_order_number ?? editingOrder.id}`,
                    )
                  : t('طلب طاولة جديد', 'New Table Order')}
              </h1>
              <Badge tone={mode === 'edit' ? 'warn' : 'accent'}>
                {mode === 'edit' ? t('وضع التعديل', 'Editing') : t('صالة', 'Dine-in')}
              </Badge>
            </div>
          </div>
        </div>

        <div className="wo-topbar-end">
          {requiresTable && (
            <button
              type="button"
              className={`wo-table-btn${activeTable ? ' has-table' : ' needs-table'}`}
              onClick={() => setTablePickerOpen(true)}
            >
              <Icon name="table" size={16} />
              <span>
                {activeTable
                  ? `${t(`طاولة ${activeTable.number}`, `Table ${activeTable.number}`)} · ${activeTable.capacity} ${t('مقاعد', 'seats')}`
                  : t('اختر الطاولة *', 'Select Table *')}
              </span>
              <span className="ids-muted" style={{ fontSize: 10 }}>
                ▼
              </span>
            </button>
          )}
          <div className="wo-topbar-summary">
            <span className="ids-muted">{t('الأصناف:', 'Items:')}</span>
            <strong className="ids-num">{totalUnits}</strong>
            <span className="ids-muted">·</span>
            <strong className="ids-num" style={{ color: 'var(--ids-accent)' }}>
              {moneyFmt(subtotal)} {currencySymbol}
            </strong>
          </div>
        </div>
      </header>

      {/* Mobile / Tablet View Switcher */}
      <div className="wo-mobile-tabs">
        <button
          type="button"
          className={`wo-mobile-tab${mobilePane === 'menu' ? ' is-active' : ''}`}
          onClick={() => setMobilePane('menu')}
        >
          <Icon name="coffee" size={15} />
          <span>{t('قائمة الأصناف', 'Menu')}</span>
          <Badge tone="neutral">{filteredProducts.length}</Badge>
        </button>
        <button
          type="button"
          className={`wo-mobile-tab${mobilePane === 'ticket' ? ' is-active' : ''}`}
          onClick={() => setMobilePane('ticket')}
        >
          <Icon name="bag" size={15} />
          <span>{t('تذكرة الطلب', 'Ticket')}</span>
          <Badge tone={totalUnits > 0 ? 'accent' : 'neutral'}>{totalUnits}</Badge>
        </button>
      </div>

      {/* Main 2-Column Split */}
      <div className="wo-layout">
        {/* Menu Pane */}
        <section className={`wo-menu-pane${mobilePane === 'menu' ? ' is-visible' : ''}`}>
          <div className="wo-menu-controls">
            <div className="wo-search-box">
              <span className="ids-input-icon">
                <Icon name="search" size={16} />
              </span>
              <input
                type="text"
                className="wo-search-input"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t('ابحث بسرعة عن صنف أو مشروب...', 'Quick search menu items...')}
              />
              {search && (
                <button
                  type="button"
                  className="ids-input-action"
                  onClick={() => setSearch('')}
                  aria-label={t('مسح البحث', 'Clear search')}
                >
                  ✕
                </button>
              )}
            </div>

            <div className="wo-cat-strip" role="tablist" aria-label={t('فئات القائمة', 'Menu categories')}>
              <button
                type="button"
                className={`wo-cat-pill${selectedCategoryId === 'all' ? ' is-active' : ''}`}
                onClick={() => setSelectedCategoryId('all')}
              >
                <span>{t('الكل', 'All')}</span>
                <span className="wo-cat-count ids-num">{catalog.products.length}</span>
              </button>
              {catalog.categories.map((cat) => (
                <button
                  key={cat.id}
                  type="button"
                  className={`wo-cat-pill${selectedCategoryId === cat.id ? ' is-active' : ''}`}
                  onClick={() => setSelectedCategoryId(cat.id)}
                >
                  <span>{isAr ? cat.name_ar || cat.name : cat.name_en || cat.name}</span>
                  <span className="wo-cat-count ids-num">{categoryCounts.get(cat.id) ?? 0}</span>
                </button>
              ))}
            </div>
          </div>

          {filteredProducts.length === 0 ? (
            <div className="wo-empty-menu">
              <Alert tone="info">{t('لا توجد أصناف مطابقة للبحث.', 'No matching menu items.')}</Alert>
            </div>
          ) : (
            <>
            <div className="wo-product-grid">
              {paginatedProducts.map((prod) => {
                const isUnavailable = prod.is_available === false;
                const variants = prod.variants.filter((v) => v.is_available);
                const singleMode = variants.length <= 1;
                const firstVariant = variants[0] ?? null;
                const qtyInCart = productQtyMap.get(prod.id) ?? 0;
                const modGroups = getProductModifierGroups(prod, catalog.modifier_groups ?? []);
                const hasMods = modGroups.length > 0;
                const disabledSingle =
                  isUnavailable || (prod.variants.length > 0 && variants.length === 0);

                return (
                  <article
                    key={prod.id}
                    role="button"
                    tabIndex={disabledSingle || isUnavailable ? -1 : 0}
                    aria-disabled={disabledSingle || isUnavailable}
                    className={`wo-prod-card${isUnavailable ? ' is-unavailable' : ''}${qtyInCart > 0 ? ' in-cart' : ''}`}
                    onClick={() => {
                      if (singleMode) {
                        if (!disabledSingle) addLine(prod, firstVariant);
                      } else if (!isUnavailable) {
                        setCustomizeDialogState({
                          product: prod,
                          initialVariantId: firstVariant ? firstVariant.id : null,
                          initialModifierIds: [],
                          initialNotes: '',
                        });
                      }
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        if (singleMode) {
                          if (!disabledSingle) addLine(prod, firstVariant);
                        } else if (!isUnavailable) {
                          setCustomizeDialogState({
                            product: prod,
                            initialVariantId: firstVariant ? firstVariant.id : null,
                            initialModifierIds: [],
                            initialNotes: '',
                          });
                        }
                      }
                    }}
                  >
                    <div className="wo-prod-head">
                      <div className="wo-prod-title-wrap">
                        <strong className="wo-prod-name">{prod.name}</strong>
                        {prod.category && (
                          <span className="wo-prod-cat">{prod.category}</span>
                        )}
                      </div>
                      <div className="wo-prod-badges">
                        {qtyInCart > 0 && (
                          <span className="wo-qty-chip ids-num">×{qtyInCart}</span>
                        )}
                        {isUnavailable && (
                          <Badge tone="bad">{t('غير متاح', 'Unavailable')}</Badge>
                        )}
                      </div>
                    </div>

                    {singleMode ? (
                      <div className="wo-prod-single-foot">
                        <button
                          type="button"
                          className="wo-add-main-btn"
                          disabled={disabledSingle}
                          onClick={(e) => {
                            e.stopPropagation();
                            addLine(prod, firstVariant);
                          }}
                        >
                          <span className="wo-price ids-num">
                            {moneyFmt(firstVariant?.price ?? prod.base_price)}{' '}
                            <small>{currencySymbol}</small>
                          </span>
                          <span className="wo-add-cta">
                            <Icon name="plus" size={14} />
                            {t('إضافة', 'Add')}
                          </span>
                        </button>
                        {hasMods && !disabledSingle && (
                          <button
                            type="button"
                            className="wo-mod-quick-btn"
                            title={t('تخصيص الإضافات', 'Customize add-ons')}
                            onClick={(e) => {
                              e.stopPropagation();
                              setCustomizeDialogState({
                                product: prod,
                                initialVariantId: firstVariant ? firstVariant.id : null,
                                initialModifierIds: [],
                                initialNotes: '',
                              });
                            }}
                          >
                            {t('+ إضافات', '+ Add-ons')}
                          </button>
                        )}
                      </div>
                    ) : (
                      <div className="wo-variant-grid">
                        {variants.map((v) => (
                          <button
                            key={v.id}
                            type="button"
                            className="wo-variant-btn"
                            disabled={isUnavailable}
                            onClick={(e) => {
                              e.stopPropagation();
                              addLine(prod, v);
                            }}
                          >
                            <span className="wo-variant-size">{v.size}</span>
                            <strong className="wo-variant-price ids-num">
                              {moneyFmt(v.price)}
                            </strong>
                          </button>
                        ))}
                      </div>
                    )}
                  </article>
                );
              })}
            </div>
            <Pagination
              totalItems={filteredProducts.length}
              page={menuPage}
              pageSize={menuPageSize}
              pageSizeOptions={[12, 24, 36]}
              compact
              onPageChange={setMenuPage}
              onPageSizeChange={setMenuPageSize}
            />
            </>
          )}
        </section>

        {/* Ticket Pane */}
        <aside className={`wo-ticket-pane${mobilePane === 'ticket' ? ' is-visible' : ''}`}>
          <div className="wo-ticket-head">
            <div>
              <h2>{t('تذكرة الطلب', 'Order Ticket')}</h2>
              <span className="ids-muted" style={{ fontSize: 12 }}>
                {activeTable
                  ? t(`طاولة ${activeTable.number} · ${totalUnits} صنف`, `Table ${activeTable.number} · ${totalUnits} items`)
                  : t(`${totalUnits} صنف مضاف`, `${totalUnits} items added`)}
              </span>
            </div>
            {mode === 'create' && cart.length > 0 && (
              <Button
                type="button"
                size="compact"
                variant="ghost"
                icon="trash"
                onClick={() => {
                  setCart([]);
                  setExpandedNotes({});
                }}
              >
                {t('إفراغ', 'Clear')}
              </Button>
            )}
          </div>

          <div className="wo-ticket-lines">
            {cart.length === 0 ? (
              <div className="wo-empty-ticket">
                <Icon name="bag" size={32} />
                <strong>{t('التذكرة فارغة', 'Ticket is empty')}</strong>
                <span className="ids-muted" style={{ fontSize: 12.5 }}>
                  {t('اضغط على أي صنف من القائمة لإضافته فوراً', 'Tap any item on the menu to add it')}
                </span>
              </div>
            ) : (
              cart.map((line) => {
                const matchedProd = catalog.products.find((p) => p.id === line.productId);
                const lineGroups = matchedProd
                  ? getProductModifierGroups(matchedProd, catalog.modifier_groups ?? [])
                  : [];
                const noteVisible = Boolean(expandedNotes[line.lineId] || line.notes.trim());

                return (
                  <div key={line.lineId} className="wo-line-card">
                    <div className="wo-line-top">
                      <div className="wo-line-info">
                        <strong className="wo-line-name">
                          {line.productName}
                          {line.variantSize && line.variantSize !== 'قياسي' && (
                            <span className="wo-line-size"> ({line.variantSize})</span>
                          )}
                        </strong>
                        {line.modifiers.length > 0 && (
                          <div className="wo-line-mods">
                            {line.modifiers.map((m) => (
                              <span key={m.id} className="wo-line-mod-chip">
                                + {m.name}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>
                      <strong className="wo-line-total ids-num">
                        {moneyFmt(line.unitPrice * line.quantity)}
                        <small> {currencySymbol}</small>
                      </strong>
                    </div>

                    <div className="wo-line-controls">
                      <div className="wo-stepper">
                        <button
                          type="button"
                          className="wo-step-btn"
                          onClick={() => updateQty(line.lineId, -1)}
                          aria-label={t('إنقاص الكمية', 'Decrease')}
                        >
                          <Icon name="minus" size={14} />
                        </button>
                        <strong className="ids-num">{line.quantity}</strong>
                        <button
                          type="button"
                          className="wo-step-btn"
                          onClick={() => updateQty(line.lineId, 1)}
                          aria-label={t('زيادة الكمية', 'Increase')}
                        >
                          <Icon name="plus" size={14} />
                        </button>
                      </div>

                      <div className="wo-line-actions">
                        {matchedProd && (lineGroups.length > 0 || matchedProd.variants.length > 1) && (
                          <button
                            type="button"
                            className={`wo-chip-action${line.modifiers.length > 0 ? ' is-accent' : ''}`}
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
                          </button>
                        )}
                        <button
                          type="button"
                          className={`wo-chip-action${line.notes.trim() ? ' is-accent' : ''}`}
                          onClick={() =>
                            setExpandedNotes((prev) => ({
                              ...prev,
                              [line.lineId]: !prev[line.lineId],
                            }))
                          }
                        >
                          {noteVisible ? t('إخفاء الملاحظة', 'Hide note') : t('+ ملاحظة', '+ Note')}
                        </button>
                        <button
                          type="button"
                          className="wo-trash-btn"
                          onClick={() => removeLine(line.lineId)}
                          aria-label={t('حذف الصنف', 'Remove item')}
                          title={t('حذف الصنف', 'Remove item')}
                        >
                          <Icon name="trash" size={14} />
                        </button>
                      </div>
                    </div>

                    {noteVisible && (
                      <input
                        className="ids-input wo-line-note-input"
                        placeholder={t('ملاحظة للباريستا (مثلاً: بدون سكر، زيادة ثلج...)', 'Barista note for this item...')}
                        value={line.notes}
                        onChange={(e) => updateLineNote(line.lineId, e.target.value)}
                      />
                    )}
                  </div>
                );
              })
            )}
          </div>

          <div className="wo-ticket-foot">
            <input
              className="ids-input wo-order-note-input"
              placeholder={t('ملاحظة عامة للطلب بالكامل (اختياري)...', 'Whole-order note (optional)...')}
              value={orderNotes}
              onChange={(e) => setOrderNotes(e.target.value)}
            />

            <div className="wo-total-bar">
              <span>{t('إجمالي الطلب', 'Order Total')}</span>
              <strong className="ids-num">
                {moneyFmt(subtotal)} <small>{currencySymbol}</small>
              </strong>
            </div>

            <div className="wo-foot-btns">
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
        </aside>
      </div>

      {/* Visual Table Picker Dialog */}
      <Dialog
        open={tablePickerOpen}
        onClose={() => setTablePickerOpen(false)}
        size="lg"
        title={t('اختيار الطاولة', 'Select Table')}
        footer={
          <Button type="button" variant="secondary" onClick={() => setTablePickerOpen(false)}>
            {t('إغلاق', 'Close')}
          </Button>
        }
      >
        <div style={{ display: 'grid', gap: 12 }}>
          <Input
            label={t('بحث عن طاولة', 'Search Tables')}
            leadingIcon="search"
            value={tableSearch}
            onChange={(e) => setTableSearch(e.target.value)}
            placeholder={t('رقم الطاولة أو المنطقة أو السعة...', 'Table number, area, or seats...')}
          />
          {tableAreas.length > 0 && (
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <Button
                type="button"
                size="compact"
                variant={tableAreaFilter === 'all' ? 'primary' : 'secondary'}
                onClick={() => setTableAreaFilter('all')}
              >
                {t('كل المناطق', 'All Areas')}
              </Button>
              {tableAreas.map((area) => (
                <Button
                  key={area}
                  type="button"
                  size="compact"
                  variant={tableAreaFilter === area ? 'primary' : 'secondary'}
                  onClick={() => setTableAreaFilter(area)}
                >
                  {area}
                </Button>
              ))}
            </div>
          )}
          {filteredTables.length === 0 ? (
            <Alert tone="info">{t('لا توجد طاولات مطابقة.', 'No matching tables.')}</Alert>
          ) : (
            <div className="wo-table-picker-grid">
              {filteredTables.map((tb) => {
                const isSelected = selectedTableId === tb.id;
                return (
                  <button
                    key={tb.id}
                    type="button"
                    className={`wo-table-tile${isSelected ? ' is-selected' : ''}`}
                    onClick={() => {
                      setSelectedTableId(tb.id);
                      setTablePickerOpen(false);
                    }}
                  >
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', width: '100%' }}>
                      <strong className="ids-num" style={{ fontSize: 18 }}>
                        #{tb.number}
                      </strong>
                      <Badge tone={tb.status === 'available' ? 'good' : tb.status === 'occupied' ? 'warn' : 'info'}>
                        {tb.status === 'available'
                          ? t('متاحة', 'Available')
                          : tb.status === 'occupied'
                            ? t('مشغولة', 'Occupied')
                            : t('محجوزة', 'Reserved')}
                      </Badge>
                    </div>
                    <div className="ids-muted" style={{ fontSize: 12 }}>
                      {tb.capacity} {t('مقاعد', 'seats')}
                      {tb.location ? ` · ${tb.location}` : ''}
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </Dialog>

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
