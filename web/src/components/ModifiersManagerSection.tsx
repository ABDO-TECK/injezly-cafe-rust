import { useMemo, useState } from 'react';
import {
  Alert,
  Badge,
  Button,
  Dialog,
  Input,
  Select,
  Surface,
  Switch,
  useToast,
} from './iids';
import {
  apiClient,
  ApiError,
  type MaterialStockItem,
  type ModifierGroup,
  type OwnerCategory,
  type OwnerProduct,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { compatibleUnits, formatQty, unitShortLabel } from '../lib/units';

interface OptionDraftRow {
  id?: number | null;
  name: string;
  price: string;
  material_id: string;
  deduct_quantity: string;
  deduct_unit: string;
  is_active: boolean;
}

export interface ModifiersManagerSectionProps {
  mode: 'owner' | 'manager';
  branchId?: number | null;
  categories: OwnerCategory[];
  products: OwnerProduct[];
  materials: MaterialStockItem[];
  groups: ModifierGroup[];
  onReload: () => void | Promise<void>;
}

export function ModifiersManagerSection({
  mode,
  branchId = null,
  categories,
  products,
  materials,
  groups,
  onReload,
}: ModifiersManagerSectionProps) {
  const { isAr, t } = useI18n();
  const { pushToast } = useToast();

  const [modalOpen, setModalOpen] = useState(false);
  const [editingGroup, setEditingGroup] = useState<ModifierGroup | null>(null);
  const [name, setName] = useState('');
  const [selectionMode, setSelectionMode] = useState<'single' | 'multiple'>('multiple');
  const [isRequired, setIsRequired] = useState(false);
  const [maxSelections, setMaxSelections] = useState('');
  const [isActive, setIsActive] = useState(true);
  const [options, setOptions] = useState<OptionDraftRow[]>([]);
  const [linkedCats, setLinkedCats] = useState<number[]>([]);
  const [linkedProds, setLinkedProds] = useState<number[]>([]);
  const [saving, setSaving] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<ModifierGroup | null>(null);
  const [deleting, setDeleting] = useState(false);

  const uniqueMaterials = useMemo(() => {
    const map = new Map<number, MaterialStockItem>();
    for (const m of materials) {
      if (!map.has(m.material_id)) map.set(m.material_id, m);
    }
    return Array.from(map.values());
  }, [materials]);

  function openCreate() {
    setEditingGroup(null);
    setName('');
    setSelectionMode('multiple');
    setIsRequired(false);
    setMaxSelections('');
    setIsActive(true);
    setOptions([
      {
        name: '',
        price: '0',
        material_id: '',
        deduct_quantity: '0',
        deduct_unit: 'piece',
        is_active: true,
      },
    ]);
    setLinkedCats([]);
    setLinkedProds([]);
    setModalOpen(true);
  }

  function openEdit(g: ModifierGroup) {
    setEditingGroup(g);
    setName(g.name);
    setSelectionMode(g.selection_mode);
    setIsRequired(g.is_required);
    setMaxSelections(g.max_selections != null ? String(g.max_selections) : '');
    setIsActive(g.is_active);
    setOptions(
      g.options.map((o) => ({
        id: o.id,
        name: o.name,
        price: String(o.price ?? '0'),
        material_id: o.material_id ? String(o.material_id) : '',
        deduct_quantity: String(o.deduct_quantity ?? 0),
        deduct_unit: o.deduct_unit || o.material_unit || 'piece',
        is_active: o.is_active,
      })),
    );
    setLinkedCats(g.category_ids);
    setLinkedProds(g.product_ids);
    setModalOpen(true);
  }

  function addOptionRow() {
    setOptions((prev) => [
      ...prev,
      {
        name: '',
        price: '0',
        material_id: '',
        deduct_quantity: '0',
        deduct_unit: 'piece',
        is_active: true,
      },
    ]);
  }

  async function handleSave() {
    const cleanName = name.trim();
    if (!cleanName) {
      pushToast(t('اكتب اسم مجموعة الإضافات أولاً', 'Enter add-on group name'), 'warn');
      return;
    }
    const validOptions = options
      .filter((o) => o.name.trim())
      .map((o) => ({
        id: o.id ?? null,
        name: o.name.trim(),
        price: o.price.trim() || '0',
        material_id: o.material_id ? Number(o.material_id) : null,
        deduct_quantity: o.material_id ? o.deduct_quantity.trim() || '0' : '0',
        deduct_unit: o.deduct_unit || 'piece',
        is_active: o.is_active,
      }));

    if (validOptions.length === 0) {
      pushToast(t('أضف خيار إضافة واحداً على الأقل بالاسم', 'Add at least one add-on option'), 'warn');
      return;
    }

    const parsedMax =
      selectionMode === 'multiple' && maxSelections.trim()
        ? Math.max(1, Math.round(Number(maxSelections)))
        : null;

    const payload = {
      ...(mode === 'manager' ? { branch_id: branchId } : {}),
      name: cleanName,
      selection_mode: selectionMode,
      is_required: isRequired,
      max_selections: parsedMax,
      sort_order: editingGroup?.sort_order ?? groups.length,
      is_active: isActive,
      options: validOptions,
      category_ids: linkedCats,
      product_ids: linkedProds,
    };

    setSaving(true);
    try {
      if (mode === 'owner') {
        if (editingGroup) {
          await apiClient.updateOwnerModifier(editingGroup.id, payload);
        } else {
          await apiClient.createOwnerModifier(payload);
        }
      } else {
        if (editingGroup) {
          await apiClient.updateManagerModifier(editingGroup.id, payload);
        } else {
          await apiClient.createManagerModifier(payload);
        }
      }
      pushToast(
        editingGroup
          ? t('تم تحديث مجموعة الإضافات بنجاح', 'Add-on group updated')
          : t('تم إنشاء مجموعة الإضافات بنجاح', 'Add-on group created'),
        'good',
      );
      setModalOpen(false);
      await onReload();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر حفظ مجموعة الإضافات', 'Failed to save add-on group'),
        'bad',
      );
    } finally {
      setSaving(false);
    }
  }

  async function handleConfirmDelete() {
    if (!deleteTarget) return;
    setDeleting(true);
    try {
      if (mode === 'owner') {
        await apiClient.deleteOwnerModifier(deleteTarget.id);
      } else {
        await apiClient.deleteManagerModifier(deleteTarget.id, branchId);
      }
      pushToast(t('تم حذف مجموعة الإضافات', 'Add-on group deleted'), 'good');
      setDeleteTarget(null);
      await onReload();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر حذف مجموعة الإضافات', 'Delete failed'),
        'bad',
      );
    } finally {
      setDeleting(false);
    }
  }

  return (
    <>
      <Surface
        title={t('الإضافات الاختيارية والخصائص (Add-ons)', 'Add-ons & Modifiers')}
        subtitle={t(
          'أنشئ مجموعات إضافات (مثل: قرنفل، نعناع، شوت إضافي، نوع الحليب) واربطها بفئة كاملة أو بأصناف محددة لتظهر تحت الصنف في الكاشير والباريستا والفاتورة.',
          'Create optional or required add-ons (e.g. Clove, Mint, Extra Shot) and attach them to categories or products.',
        )}
        action={
          <Button size="compact" variant="primary" icon="plus" onClick={openCreate}>
            {t('إضافة مجموعة إضافات', 'New Add-on Group')}
          </Button>
        }
      >
        {groups.length === 0 ? (
          <Alert tone="info">
            {t(
              'لا توجد إضافات مسجلة بعد. اضغط "إضافة مجموعة إضافات" لإنشاء أول مجموعة (مثل: إضافات الشاي، إضافات القهوة) — أو اتركها فارغة إذا كان النشاط لا يحتاج إضافات.',
              'No add-on groups yet. Click "New Add-on Group" to create one, or leave empty if not needed.',
            )}
          </Alert>
        ) : (
          <div className="mgr-prod-grid">
            {groups.map((g) => {
              const isCentralReadonly = mode === 'manager' && g.branch_id == null;
              return (
                <div key={g.id} className={`mgr-prod-card ${!g.is_active ? 'is-disabled' : ''}`}>
                  <div className="mgr-prod-head">
                    <div>
                      <strong>{g.name}</strong>
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 6 }}>
                        <Badge tone={g.is_required ? 'warn' : 'info'}>
                          {g.is_required ? t('إجباري', 'Required') : t('اختياري', 'Optional')}
                        </Badge>
                        <Badge tone="neutral">
                          {g.selection_mode === 'single' ? t('اختيار واحد', 'Single') : t('متعدد', 'Multiple')}
                        </Badge>
                        {g.branch_id == null ? (
                          <Badge tone="accent">{t('مركزي', 'Central')}</Badge>
                        ) : (
                          <Badge tone="good">{t('الفرع', 'Branch')}</Badge>
                        )}
                        {!g.is_active && <Badge tone="bad">{t('متوقف', 'Paused')}</Badge>}
                      </div>
                    </div>
                  </div>

                  <div className="mgr-variant-list">
                    {g.options.map((opt) => (
                      <div key={opt.id} className="mgr-variant-row">
                        <div>
                          <strong>{opt.name}</strong>
                          {opt.material_name && opt.deduct_quantity > 0 && (
                            <div className="ids-muted" style={{ fontSize: 11 }}>
                              {t('يخصم:', 'Deducts:')} {formatQty(opt.deduct_quantity)}{' '}
                              {unitShortLabel(opt.deduct_unit, isAr)} {opt.material_name}
                            </div>
                          )}
                        </div>
                        <span className="ids-num" style={{ fontWeight: 700 }}>
                          {Number(opt.price) > 0 ? `+${Number(opt.price).toFixed(2)}` : t('مجاني', 'Free')}
                        </span>
                      </div>
                    ))}
                  </div>

                  <div className="ids-muted" style={{ fontSize: 12 }}>
                    {t('مرتبط بـ:', 'Linked to:')}{' '}
                    <span className="ids-num">{g.category_ids.length}</span> {t('فئة', 'categories')} ·{' '}
                    <span className="ids-num">{g.product_ids.length}</span> {t('صنف', 'products')}
                  </div>

                  <div className="mgr-row-actions">
                    <Button
                      size="compact"
                      variant="secondary"
                      disabled={isCentralReadonly}
                      title={
                        isCentralReadonly
                          ? t('تم إنشاؤها من لوحة المالك', 'Managed centrally by Owner')
                          : undefined
                      }
                      onClick={() => openEdit(g)}
                    >
                      {isCentralReadonly ? t('مركزي (للقراءة)', 'Central') : t('تعديل', 'Edit')}
                    </Button>
                    {!isCentralReadonly && (
                      <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteTarget(g)}>
                        {t('حذف', 'Delete')}
                      </Button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Surface>

      {/* Create / Edit Modifier Group Modal */}
      <Dialog
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        size="xl"
        title={
          editingGroup
            ? t(`تعديل مجموعة الإضافات: ${editingGroup.name}`, `Edit Add-on Group: ${editingGroup.name}`)
            : t('إضافة مجموعة إضافات جديدة', 'New Add-on Group')
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setModalOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={saving} onClick={() => void handleSave()}>
              {editingGroup ? t('حفظ التعديلات', 'Save Changes') : t('إنشاء المجموعة', 'Create Group')}
            </Button>
          </>
        }
      >
        <div className="ids-dialog-split">
          <div style={{ display: 'grid', gap: 12 }}>
            <Input
              label={t('اسم المجموعة * (مثال: إضافات الشاي / نكهات القهوة)', 'Group Name * (e.g. Tea Add-ons)')}
              value={name}
              onChange={(e) => setName(e.target.value)}
              autoFocus
            />

            <div className="ids-form-2">
              <Select
                label={t('طريقة الاختيار', 'Selection Mode')}
                value={selectionMode}
                onChange={(e) => setSelectionMode(e.target.value === 'single' ? 'single' : 'multiple')}
                options={[
                  { value: 'multiple', label: t('اختيارات متعددة (مثلاً قرنفل + نعناع)', 'Multiple choices') },
                  { value: 'single', label: t('اختيار واحد فقط (مثلاً نوع الحليب)', 'Single choice only') },
                ]}
              />
              {selectionMode === 'multiple' ? (
                <Input
                  label={t('أقصى عدد للاختيارات (اختياري)', 'Max Selections (Optional)')}
                  type="number"
                  min="1"
                  placeholder={t('بدون حد', 'Unlimited')}
                  value={maxSelections}
                  onChange={(e) => setMaxSelections(e.target.value)}
                  dir="ltr"
                />
              ) : (
                <div style={{ alignSelf: 'end', paddingBottom: 6 }}>
                  <Badge tone="neutral">{t('حد أقصى: 1 تلقائياً', 'Max: 1 option')}</Badge>
                </div>
              )}
            </div>

            <div style={{ display: 'grid', gap: 8, padding: 10, borderRadius: 10, border: '1px solid var(--ids-border)', background: 'var(--ids-raised)' }}>
              <Switch
                checked={isRequired}
                onChange={setIsRequired}
                label={t(
                  'اختيار إجباري على الكاشير (يفتح نافذة الاختيار تلقائياً عند طلب الصنف)',
                  'Required selection (auto-prompts Cashier on tap)',
                )}
              />
              <Switch checked={isActive} onChange={setIsActive} label={t('تفعيل المجموعة', 'Active')} />
            </div>

            {categories.length > 0 && (
              <div>
                <div className="ids-field-label" style={{ marginBottom: 6 }}>
                  {t('تطبيق على فئات كاملة (اختياري)', 'Attach to Whole Categories (Optional)')}
                </div>
                <div className="own-branch-checks">
                  {categories.map((c) => (
                    <label key={c.id} className="own-check-pill">
                      <input
                        type="checkbox"
                        checked={linkedCats.includes(c.id)}
                        onChange={(e) =>
                          setLinkedCats((prev) =>
                            e.target.checked ? [...prev, c.id] : prev.filter((id) => id !== c.id),
                          )
                        }
                      />
                      <span>{c.name}</span>
                    </label>
                  ))}
                </div>
              </div>
            )}

            {products.length > 0 && (
              <div>
                <div className="ids-field-label" style={{ marginBottom: 6 }}>
                  {t('أو تطبيق على أصناف محددة (اختياري)', 'Or Attach to Specific Products (Optional)')}
                </div>
                <div className="own-branch-checks" style={{ maxHeight: 150, overflowY: 'auto' }}>
                  {products.map((p) => (
                    <label key={p.id} className="own-check-pill">
                      <input
                        type="checkbox"
                        checked={linkedProds.includes(p.id)}
                        onChange={(e) =>
                          setLinkedProds((prev) =>
                            e.target.checked ? [...prev, p.id] : prev.filter((id) => id !== p.id),
                          )
                        }
                      />
                      <span>{p.name}</span>
                    </label>
                  ))}
                </div>
              </div>
            )}
          </div>

          <div style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <strong>{t('خيارات الإضافة *', 'Add-on Options *')}</strong>
              <Button size="compact" variant="secondary" icon="plus" onClick={addOptionRow}>
                {t('إضافة خيار', 'Add Option')}
              </Button>
            </div>

            {options.map((opt, idx) => {
              const linkedMat = uniqueMaterials.find((m) => String(m.material_id) === opt.material_id);
              const compatUnits = linkedMat ? compatibleUnits(linkedMat.unit) : [];
              return (
                <div
                  key={idx}
                  style={{
                    display: 'grid',
                    gap: 8,
                    padding: 10,
                    borderRadius: 10,
                    border: '1px solid var(--ids-border)',
                    background: 'var(--ids-raised)',
                  }}
                >
                  <div style={{ display: 'grid', gridTemplateColumns: '1.4fr 0.8fr auto', gap: 8, alignItems: 'end' }}>
                    <Input
                      label={t('اسم الإضافة', 'Option Name')}
                      placeholder={t('مثال: قرنفل، نعناع، شوت إضافي...', 'e.g. Clove, Mint, Extra Shot')}
                      value={opt.name}
                      onChange={(e) =>
                        setOptions((prev) =>
                          prev.map((row, i) => (i === idx ? { ...row, name: e.target.value } : row)),
                        )
                      }
                    />
                    <Input
                      label={t('السعر الإضافي (0 = مجاني)', 'Price (0 = free)')}
                      type="number"
                      step="0.01"
                      min="0"
                      value={opt.price}
                      onChange={(e) =>
                        setOptions((prev) =>
                          prev.map((row, i) => (i === idx ? { ...row, price: e.target.value } : row)),
                        )
                      }
                      dir="ltr"
                    />
                    {options.length > 1 && (
                      <Button
                        size="compact"
                        variant="danger"
                        icon="trash"
                        onClick={() => setOptions((prev) => prev.filter((_, i) => i !== idx))}
                      >
                        {t('حذف', 'Del')}
                      </Button>
                    )}
                  </div>

                  {uniqueMaterials.length > 0 && (
                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: linkedMat ? '1.3fr 0.7fr 0.8fr' : '1fr',
                        gap: 8,
                        alignItems: 'end',
                      }}
                    >
                      <Select
                        label={t('خصم من مادة خام بالمخزون (اختياري)', 'Deduct Raw Material (Optional)')}
                        value={opt.material_id}
                        onChange={(e) => {
                          const nextMat = uniqueMaterials.find(
                            (m) => String(m.material_id) === e.target.value,
                          );
                          setOptions((prev) =>
                            prev.map((row, i) =>
                              i === idx
                                ? {
                                    ...row,
                                    material_id: e.target.value,
                                    deduct_unit: nextMat?.unit ?? row.deduct_unit,
                                    deduct_quantity:
                                      nextMat && Number(row.deduct_quantity) <= 0 ? '1' : row.deduct_quantity,
                                  }
                                : row,
                            ),
                          );
                        }}
                        options={[
                          { value: '', label: t('بدون خصم مخزون', 'No Inventory Deduction') },
                          ...uniqueMaterials.map((m) => ({
                            value: String(m.material_id),
                            label: `${m.name} (${unitShortLabel(m.unit, isAr)})`,
                          })),
                        ]}
                      />
                      {linkedMat && (
                        <>
                          <Input
                            label={t('الكمية المخصومة', 'Deduct Qty')}
                            type="number"
                            step="any"
                            min="0"
                            value={opt.deduct_quantity}
                            onChange={(e) =>
                              setOptions((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, deduct_quantity: e.target.value } : row,
                                ),
                              )
                            }
                            dir="ltr"
                          />
                          <Select
                            label={t('الوحدة', 'Unit')}
                            value={opt.deduct_unit}
                            onChange={(e) =>
                              setOptions((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, deduct_unit: e.target.value } : row,
                                ),
                              )
                            }
                            options={compatUnits.map((u) => ({
                              value: u.code,
                              label: isAr ? u.symbol_ar : u.symbol_en,
                            }))}
                          />
                        </>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </Dialog>

      <Dialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        size="sm"
        title={t('حذف مجموعة الإضافات', 'Delete Add-on Group')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={deleting} onClick={() => void handleConfirmDelete()}>
              {t('تأكيد الحذف', 'Confirm Delete')}
            </Button>
          </>
        }
      >
        {deleteTarget && (
          <Alert tone="bad">
            {t(
              `هل تريد حذف مجموعة الإضافات "${deleteTarget.name}" نهائياً؟ (الطلبات السابقة ستحتفظ بسجلها).`,
              `Delete add-on group "${deleteTarget.name}" permanently?`,
            )}
          </Alert>
        )}
      </Dialog>
    </>
  );
}
