import { useEffect, useMemo, useState } from 'react';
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
  type BranchAvailabilityCatalog,
  type MaterialStockItem,
  type OwnerBranch,
  type OwnerCatalog,
  type OwnerCategory,
  type OwnerProduct,
  type VariantRecipeInput,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import {
  compatibleUnits,
  formatQty,
  getUnitDef,
  MEASUREMENT_UNITS,
  unitShortLabel,
} from '../lib/units';

export interface CatalogManagerPanelProps {
  mode: 'owner' | 'manager';
  branchId?: number | null;
  catalog: OwnerCatalog;
  branches?: OwnerBranch[];
  availability?: BranchAvailabilityCatalog | null;
  materials?: MaterialStockItem[];
  onReload: () => void | Promise<void>;
  onToggleCategoryAvailability?: (categoryId: number, next: boolean) => Promise<void>;
  onToggleProductAvailability?: (productId: number, next: boolean) => Promise<void>;
  onToggleVariantAvailability?: (variantId: number, next: boolean) => Promise<void>;
  busySwitchKey?: string | null;
}

interface RecipeDraftRow {
  material_id: string;
  quantity: string;
  unit: string;
}

interface VariantDraftRow {
  id?: number | null;
  size: string;
  price: string;
  cost_price: string;
  stock_deduction_qty: string;
  stock_deduction_unit: string;
  recipes: RecipeDraftRow[];
}

export function CatalogManagerPanel({
  mode,
  branchId = null,
  catalog,
  branches = [],
  availability = null,
  materials = [],
  onReload,
  onToggleCategoryAvailability,
  onToggleProductAvailability,
  onToggleVariantAvailability,
  busySwitchKey = null,
}: CatalogManagerPanelProps) {
  const { isAr, t } = useI18n();
  const { pushToast } = useToast();

  const [search, setSearch] = useState('');
  const [selectedCategoryId, setSelectedCategoryId] = useState<number | 'all'>('all');

  // Simplified Category Modal state
  const [catModalOpen, setCatModalOpen] = useState(false);
  const [editingCategory, setEditingCategory] = useState<OwnerCategory | null>(null);
  const [catName, setCatName] = useState('');
  const [catNameEn, setCatNameEn] = useState('');
  const [catDesc, setCatDesc] = useState('');
  const [catAvailable, setCatAvailable] = useState(true);
  const [catBranches, setCatBranches] = useState<number[]>([]);
  const [catShowMore, setCatShowMore] = useState(false);
  const [savingCat, setSavingCat] = useState(false);
  const [deleteCatTarget, setDeleteCatTarget] = useState<OwnerCategory | null>(null);
  const [deletingCat, setDeletingCat] = useState(false);

  // Product Modal state
  const [prodModalOpen, setProdModalOpen] = useState(false);
  const [editingProduct, setEditingProduct] = useState<OwnerProduct | null>(null);
  const [prodName, setProdName] = useState('');
  const [prodDesc, setProdDesc] = useState('');
  const [prodCategoryId, setProdCategoryId] = useState<string>('');
  const [prodPrice, setProdPrice] = useState('0');
  const [prodCostPrice, setProdCostPrice] = useState('');
  const [prodUseVariants, setProdUseVariants] = useState(false);
  const [prodAvailable, setProdAvailable] = useState(true);
  const [prodReqBarista, setProdReqBarista] = useState(true);
  const [prodStockUnit, setProdStockUnit] = useState('piece');
  const [prodTrackInventory, setProdTrackInventory] = useState(true);
  const [prodSellByWeight, setProdSellByWeight] = useState(false);
  const [prodSharedStock, setProdSharedStock] = useState(false);
  const [prodBranches, setProdBranches] = useState<number[]>([]);
  const [prodVariants, setProdVariants] = useState<VariantDraftRow[]>([]);
  const [singleDeductionQty, setSingleDeductionQty] = useState('1');
  const [singleDeductionUnit, setSingleDeductionUnit] = useState('piece');
  const [singleRecipes, setSingleRecipes] = useState<RecipeDraftRow[]>([]);
  const [savingProd, setSavingProd] = useState(false);
  const [deleteProdTarget, setDeleteProdTarget] = useState<OwnerProduct | null>(null);
  const [deletingProd, setDeletingProd] = useState(false);

  // Deduplicated unique materials list (one entry per material_id)
  const uniqueMaterials = useMemo(() => {
    const map = new Map<number, MaterialStockItem>();
    for (const m of materials) {
      if (!map.has(m.material_id)) {
        map.set(m.material_id, m);
      }
    }
    return Array.from(map.values());
  }, [materials]);

  // Fast lookups for manager availability mode
  const catAvailMap = useMemo(() => {
    const m = new Map<number, boolean>();
    if (availability) {
      for (const c of availability.categories) {
        m.set(c.id, c.is_available);
      }
    }
    return m;
  }, [availability]);

  const prodAvailMap = useMemo(() => {
    const m = new Map<number, { is_available: boolean; variants: Map<number, { is_available: boolean; stock_qty: number | null }> }>();
    if (availability) {
      for (const p of availability.products) {
        const vm = new Map<number, { is_available: boolean; stock_qty: number | null }>();
        for (const v of p.variants) {
          vm.set(v.id, { is_available: v.is_available, stock_qty: v.stock_qty });
        }
        m.set(p.id, { is_available: p.is_available, variants: vm });
      }
    }
    return m;
  }, [availability]);

  // Keep deduction unit aligned when base stock unit family changes
  useEffect(() => {
    const compat = compatibleUnits(prodStockUnit);
    if (!compat.some((u) => u.code === singleDeductionUnit)) {
      setSingleDeductionUnit(compat[0]?.code ?? prodStockUnit);
    }
    setProdVariants((prev) =>
      prev.map((v) =>
        compat.some((u) => u.code === v.stock_deduction_unit)
          ? v
          : { ...v, stock_deduction_unit: compat[0]?.code ?? prodStockUnit },
      ),
    );
  }, [prodStockUnit, singleDeductionUnit]);

  const filteredProducts = useMemo(() => {
    const q = search.trim().toLowerCase();
    return catalog.products.filter((p) => {
      if (selectedCategoryId !== 'all' && p.category_id !== selectedCategoryId) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        (p.category_name ?? '').toLowerCase().includes(q) ||
        p.variants.some((v) => v.size.toLowerCase().includes(q))
      );
    });
  }, [catalog.products, search, selectedCategoryId]);

  function openCreateCategory() {
    setEditingCategory(null);
    setCatName('');
    setCatNameEn('');
    setCatDesc('');
    setCatAvailable(true);
    setCatBranches(mode === 'owner' && branchId ? [branchId] : []);
    setCatShowMore(false);
    setCatModalOpen(true);
  }

  function openEditCategory(cat: OwnerCategory) {
    setEditingCategory(cat);
    setCatName(cat.name || cat.name_ar || '');
    setCatNameEn(cat.name_en ?? '');
    setCatDesc(cat.description ?? '');
    setCatAvailable(cat.availability);
    setCatBranches(cat.branch_ids);
    setCatShowMore(Boolean(cat.name_en || cat.description || cat.branch_ids.length > 0));
    setCatModalOpen(true);
  }

  async function handleSaveCategory() {
    const cleanName = catName.trim();
    if (!cleanName) {
      pushToast(t('اكتب اسم الفئة أولاً', 'Please enter a category name'), 'warn');
      return;
    }
    setSavingCat(true);
    try {
      if (mode === 'owner') {
        const payload = {
          name: cleanName,
          name_ar: cleanName,
          name_en: catNameEn.trim() || undefined,
          description: catDesc.trim() || undefined,
          availability: catAvailable,
          branch_ids: catBranches,
        };
        if (editingCategory) {
          await apiClient.updateOwnerCategory(editingCategory.id, payload);
        } else {
          await apiClient.createOwnerCategory(payload);
        }
      } else {
        const payload = {
          branch_id: branchId,
          name: cleanName,
          name_ar: cleanName,
          name_en: catNameEn.trim() || undefined,
          description: catDesc.trim() || undefined,
          availability: catAvailable,
        };
        if (editingCategory) {
          await apiClient.updateManagerCategory(editingCategory.id, payload);
        } else {
          await apiClient.createManagerCategory(payload);
        }
      }
      pushToast(
        editingCategory
          ? t('تم تحديث الفئة بنجاح', 'Category updated')
          : t('تمت إضافة الفئة بنجاح', 'Category created'),
        'good',
      );
      setCatModalOpen(false);
      await onReload();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الفئة', 'Failed to save category'), 'bad');
    } finally {
      setSavingCat(false);
    }
  }

  async function handleConfirmDeleteCategory() {
    if (!deleteCatTarget) return;
    setDeletingCat(true);
    try {
      if (mode === 'owner') {
        await apiClient.deleteOwnerCategory(deleteCatTarget.id);
      } else {
        await apiClient.deleteManagerCategory(deleteCatTarget.id, branchId);
      }
      pushToast(t('تم حذف الفئة بنجاح', 'Category removed'), 'good');
      if (selectedCategoryId === deleteCatTarget.id) {
        setSelectedCategoryId('all');
      }
      setDeleteCatTarget(null);
      await onReload();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف الفئة', 'Delete failed'), 'bad');
    } finally {
      setDeletingCat(false);
    }
  }

  function openCreateProduct() {
    setEditingProduct(null);
    setProdName('');
    setProdDesc('');
    setProdCategoryId(
      selectedCategoryId !== 'all'
        ? String(selectedCategoryId)
        : catalog.categories[0]
          ? String(catalog.categories[0].id)
          : '',
    );
    setProdPrice('0');
    setProdCostPrice('');
    setProdUseVariants(false);
    setProdAvailable(true);
    setProdReqBarista(true);
    setProdStockUnit('piece');
    setProdTrackInventory(true);
    setProdSellByWeight(false);
    setProdSharedStock(false);
    setProdBranches(mode === 'owner' && branchId ? [branchId] : []);
    setSingleDeductionQty('1');
    setSingleDeductionUnit('piece');
    setSingleRecipes([]);
    setProdVariants([
      {
        size: t('صغير', 'Small'),
        price: '0',
        cost_price: '',
        stock_deduction_qty: '1',
        stock_deduction_unit: 'piece',
        recipes: [],
      },
      {
        size: t('كبير', 'Large'),
        price: '0',
        cost_price: '',
        stock_deduction_qty: '1',
        stock_deduction_unit: 'piece',
        recipes: [],
      },
    ]);
    setProdModalOpen(true);
  }

  function openEditProduct(p: OwnerProduct) {
    setEditingProduct(p);
    setProdName(p.name);
    setProdDesc(p.description ?? '');
    setProdCategoryId(p.category_id ? String(p.category_id) : '');
    setProdPrice(p.price);
    setProdCostPrice(p.cost_price ?? '');
    setProdUseVariants(p.use_variants);
    setProdAvailable(p.availability);
    setProdReqBarista(p.requires_barista ?? true);
    const unitCode = p.stock_unit || 'piece';
    setProdStockUnit(unitCode);
    setProdTrackInventory(p.track_inventory ?? true);
    setProdSellByWeight(p.sell_by_weight ?? false);
    setProdSharedStock(p.shared_product_stock ?? false);
    setProdBranches(p.branch_ids);

    const firstVar = p.variants[0];
    setSingleDeductionQty(String(firstVar?.stock_deduction_qty ?? 1));
    setSingleDeductionUnit(firstVar?.stock_deduction_unit || unitCode);
    setSingleRecipes(
      (firstVar?.recipes ?? []).map((r) => ({
        material_id: String(r.material_id),
        quantity: String(r.quantity_required),
        unit: r.unit,
      })),
    );

    setProdVariants(
      p.variants.map((v) => ({
        id: v.id,
        size: v.size,
        price: v.price,
        cost_price: v.cost_price ?? '',
        stock_deduction_qty: String(v.stock_deduction_qty ?? 1),
        stock_deduction_unit: v.stock_deduction_unit || unitCode,
        recipes: (v.recipes ?? []).map((r) => ({
          material_id: String(r.material_id),
          quantity: String(r.quantity_required),
          unit: r.unit,
        })),
      })),
    );
    setProdModalOpen(true);
  }

  function toRecipeInputs(drafts: RecipeDraftRow[]): VariantRecipeInput[] {
    return drafts
      .filter((r) => Number(r.material_id) > 0 && Number(r.quantity) > 0)
      .map((r) => ({
        material_id: Number(r.material_id),
        quantity_required: r.quantity,
        unit: r.unit,
      }));
  }

  async function handleSaveProduct() {
    const cleanName = prodName.trim();
    if (!cleanName) {
      pushToast(t('اسم الصنف مطلوب', 'Product name is required'), 'warn');
      return;
    }

    const validVariants = prodUseVariants
      ? prodVariants
          .filter((v) => v.size.trim())
          .map((v) => ({
            id: v.id ?? null,
            size: v.size.trim(),
            price: v.price || '0',
            cost_price: v.cost_price.trim() || null,
            stock_deduction_qty: Number(v.stock_deduction_qty) > 0 ? v.stock_deduction_qty : '1',
            stock_deduction_unit: v.stock_deduction_unit || prodStockUnit,
            recipes: toRecipeInputs(v.recipes),
          }))
      : [
          {
            id: editingProduct?.variants[0]?.id ?? null,
            size: 'قياسي',
            price: prodPrice || '0',
            cost_price: prodCostPrice.trim() || null,
            stock_deduction_qty: Number(singleDeductionQty) > 0 ? singleDeductionQty : '1',
            stock_deduction_unit: singleDeductionUnit || prodStockUnit,
            recipes: toRecipeInputs(singleRecipes),
          },
        ];

    if (prodUseVariants && validVariants.length === 0) {
      pushToast(t('أضف حجماً واحداً على الأقل للمنتج', 'Add at least one variant'), 'warn');
      return;
    }

    setSavingProd(true);
    try {
      const common = {
        name: cleanName,
        description: prodDesc.trim() || undefined,
        category_id: prodCategoryId ? Number(prodCategoryId) : null,
        price: prodPrice || '0',
        cost_price: prodCostPrice.trim() || null,
        use_variants: prodUseVariants,
        availability: prodAvailable,
        requires_barista: prodReqBarista,
        stock_unit: prodStockUnit,
        track_inventory: prodTrackInventory,
        sell_by_weight: prodSellByWeight,
        shared_product_stock: prodSharedStock,
        variants: validVariants,
      };
      if (mode === 'owner') {
        if (editingProduct) {
          await apiClient.updateOwnerProduct(editingProduct.id, {
            ...common,
            branch_ids: prodBranches,
          });
        } else {
          await apiClient.createOwnerProduct({
            ...common,
            branch_ids: prodBranches,
          });
        }
      } else {
        if (editingProduct) {
          await apiClient.updateManagerProduct(editingProduct.id, {
            ...common,
            branch_id: branchId,
          });
        } else {
          await apiClient.createManagerProduct({
            ...common,
            branch_id: branchId,
          });
        }
      }
      pushToast(
        editingProduct
          ? t('تم تحديث بيانات الصنف بنجاح', 'Product updated')
          : t('تم إنشاء الصنف بنجاح', 'Product created'),
        'good',
      );
      setProdModalOpen(false);
      await onReload();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ الصنف', 'Save failed'), 'bad');
    } finally {
      setSavingProd(false);
    }
  }

  async function handleConfirmDeleteProduct() {
    if (!deleteProdTarget) return;
    setDeletingProd(true);
    try {
      if (mode === 'owner') {
        await apiClient.deleteOwnerProduct(deleteProdTarget.id);
      } else {
        await apiClient.deleteManagerProduct(deleteProdTarget.id, branchId);
      }
      pushToast(t('تم حذف الصنف بنجاح', 'Product removed'), 'good');
      setDeleteProdTarget(null);
      await onReload();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف الصنف', 'Delete failed'), 'bad');
    } finally {
      setDeletingProd(false);
    }
  }

  const compatibleProdUnits = useMemo(() => compatibleUnits(prodStockUnit), [prodStockUnit]);
  const unitOptions = useMemo(
    () =>
      MEASUREMENT_UNITS.map((u) => ({
        value: u.code,
        label: isAr ? u.label_ar : u.label_en,
      })),
    [isAr],
  );
  const compatUnitOptions = useMemo(
    () =>
      compatibleProdUnits.map((u) => ({
        value: u.code,
        label: isAr ? u.label_ar : u.label_en,
      })),
    [compatibleProdUnits, isAr],
  );

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      {/* Categories Section */}
      <Surface
        title={t('فئات القائمة والمنتجات', 'Menu & Store Categories')}
        subtitle={
          mode === 'owner'
            ? t('نظّم الأقسام بسهولة وخصصها للفروع', 'Organize categories cleanly across branches')
            : t('أضف وعدّل واحذف الفئات الخاصة بفرعك مباشرة', 'Create, edit, delete & toggle categories in your branch')
        }
        action={
          <Button size="compact" variant="primary" icon="plus" onClick={openCreateCategory}>
            {t('إضافة فئة', 'Add Category')}
          </Button>
        }
      >
        {catalog.categories.length === 0 ? (
          <Alert tone="info">
            {t('لا توجد فئات مسجلة بعد. اضغط "إضافة فئة" للبدء.', 'No categories yet. Click "Add Category" to start.')}
          </Alert>
        ) : (
          <div className="mgr-cat-grid">
            <div
              className="mgr-cat-card"
              style={{
                cursor: 'pointer',
                borderColor: selectedCategoryId === 'all' ? 'var(--ids-accent)' : undefined,
              }}
              onClick={() => setSelectedCategoryId('all')}
            >
              <div>
                <strong>{t('كل الفئات', 'All Categories')}</strong>
                <div className="ids-muted ids-num" style={{ fontSize: 12 }}>
                  {catalog.products.length} {t('صنف', 'products')}
                </div>
              </div>
              <Badge tone={selectedCategoryId === 'all' ? 'accent' : 'neutral'}>
                {t('عرض', 'View')}
              </Badge>
            </div>

            {catalog.categories.map((cat) => {
              const branchAvail = catAvailMap.get(cat.id) ?? cat.availability;
              const isSelected = selectedCategoryId === cat.id;
              return (
                <div
                  key={cat.id}
                  className="mgr-cat-card"
                  style={{
                    borderColor: isSelected ? 'var(--ids-accent)' : undefined,
                    flexDirection: 'column',
                    alignItems: 'stretch',
                  }}
                >
                  <div
                    style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 8, cursor: 'pointer' }}
                    onClick={() => setSelectedCategoryId(cat.id)}
                  >
                    <div>
                      <strong>{cat.name}</strong>
                      <div className="ids-muted ids-num" style={{ fontSize: 12 }}>
                        {cat.product_count} {t('أصناف', 'products')}
                        {mode === 'owner'
                          ? ` · ${cat.branch_ids.length === 0 ? t('كل الفروع', 'All branches') : `${cat.branch_ids.length} ${t('فرع', 'br')}`}`
                          : ''}
                      </div>
                    </div>
                    <Badge tone={branchAvail ? 'good' : 'bad'}>
                      {branchAvail ? t('متاح', 'Active') : t('موقوف', 'Paused')}
                    </Badge>
                  </div>

                  <div className="mgr-row-actions" style={{ justifyContent: 'space-between', alignItems: 'center', marginTop: 4 }}>
                    <div style={{ display: 'flex', gap: 6 }}>
                      <Button size="compact" variant="secondary" onClick={() => openEditCategory(cat)}>
                        {t('تعديل', 'Edit')}
                      </Button>
                      <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteCatTarget(cat)}>
                        {t('حذف', 'Delete')}
                      </Button>
                    </div>
                    {mode === 'manager' && onToggleCategoryAvailability && (
                      <Switch
                        checked={branchAvail}
                        disabled={busySwitchKey === `cat-${cat.id}`}
                        label={branchAvail ? t('ظاهر', 'On') : t('مخفي', 'Off')}
                        onChange={(next) => void onToggleCategoryAvailability(cat.id, next)}
                      />
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Surface>

      {/* Products Cards Section */}
      <Surface
        title={t('قائمة المنتجات والأحجام والتسعير', 'Products, Units & Variants')}
        subtitle={t(
          'بطاقات واضحة لعرض الأسعار، وحدات القياس، خصم المخزون، والوصفات المرتبطة',
          'Visual cards for prices, measurement units, stock deductions & raw material recipes',
        )}
        action={
          <Button size="compact" variant="primary" icon="plus" onClick={openCreateProduct}>
            {t('إضافة منتج جديد', 'Add Product')}
          </Button>
        }
      >
        <div className="mgr-filter-row">
          <div style={{ minWidth: 260, flex: '1 1 280px', maxWidth: 440 }}>
            <Input
              label={t('بحث سريع في المنتجات', 'Search Products & Variants')}
              placeholder={t('اسم الصنف، الحجم، الفئة...', 'Product name, size, category...')}
              leadingIcon="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
          <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
            {selectedCategoryId !== 'all' && (
              <Button size="compact" variant="ghost" onClick={() => setSelectedCategoryId('all')}>
                {t('عرض كل الفئات', 'Clear Category Filter')}
              </Button>
            )}
            <Badge tone="info" mono>
              {filteredProducts.length} / {catalog.products.length}
            </Badge>
          </div>
        </div>

        {filteredProducts.length === 0 ? (
          <Alert tone="info">
            {t('لا توجد منتجات مطابقة لخيارات البحث الحالية.', 'No products match the current filter.')}
          </Alert>
        ) : (
          <div className="mgr-prod-grid">
            {filteredProducts.map((prod) => {
              const mgrAvailInfo = prodAvailMap.get(prod.id);
              const isAvail = mgrAvailInfo?.is_available ?? prod.availability;
              const unitShort = unitShortLabel(prod.stock_unit, isAr);
              return (
                <div
                  key={prod.id}
                  className={`mgr-prod-card ${!isAvail ? 'is-disabled' : ''}`}
                >
                  <div className="mgr-prod-head">
                    <div>
                      <strong>{prod.name}</strong>
                      <div className="ids-muted" style={{ fontSize: 12, marginTop: 2 }}>
                        {prod.category_name ?? t('بدون فئة', 'Uncategorized')}
                        {' · '}
                        {prod.requires_barista ? t('باريستا/مطبخ', 'Kitchen') : t('مباشر', 'Direct')}
                      </div>
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, marginTop: 6 }}>
                        <Badge tone="info">
                          {t('وحدة:', 'Unit:')} {unitShort}
                        </Badge>
                        {!prod.track_inventory && (
                          <Badge tone="neutral">{t('بدون جرد', 'Untracked')}</Badge>
                        )}
                        {prod.sell_by_weight && (
                          <Badge tone="accent">{t('بيع عشري/وزن', 'By Weight')}</Badge>
                        )}
                        {prod.shared_product_stock && (
                          <Badge tone="warn">{t('مخزون موحد', 'Shared Stock')}</Badge>
                        )}
                        {mode === 'owner' && (
                          <Badge tone="neutral">
                            {prod.branch_ids.length === 0
                              ? t('كل الفروع', 'All branches')
                              : `${prod.branch_ids.length} ${t('فرع', 'br')}`}
                          </Badge>
                        )}
                      </div>
                    </div>

                    <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 6 }}>
                      <div className="mgr-row-actions">
                        <Button size="compact" variant="secondary" onClick={() => openEditProduct(prod)}>
                          {t('تعديل', 'Edit')}
                        </Button>
                        <Button
                          size="compact"
                          variant="danger"
                          icon="trash"
                          onClick={() => setDeleteProdTarget(prod)}
                        >
                          {t('حذف', 'Delete')}
                        </Button>
                      </div>
                      {mode === 'manager' && onToggleProductAvailability && (
                        <Switch
                          checked={isAvail}
                          disabled={busySwitchKey === `prod-${prod.id}`}
                          label={isAvail ? t('متاح', 'On') : t('موقوف', 'Off')}
                          onChange={(next) => void onToggleProductAvailability(prod.id, next)}
                        />
                      )}
                    </div>
                  </div>

                  <div className="mgr-variants-list">
                    {prod.variants.map((v) => {
                      const varAvail = mgrAvailInfo?.variants.get(v.id);
                      const vIsAvailable = varAvail?.is_available ?? isAvail;
                      const deductShort = unitShortLabel(v.stock_deduction_unit || prod.stock_unit, isAr);
                      const hasRecipes = (v.recipes?.length ?? 0) > 0;
                      return (
                        <div key={v.id} className="mgr-variant-row">
                          <div>
                            <div style={{ fontWeight: 600 }}>{v.size}</div>
                            <div className="ids-muted ids-num" style={{ fontSize: 12 }}>
                              {v.price}
                              {v.cost_price ? ` (${t('تكلفة', 'cost')}: ${v.cost_price})` : ''}
                              {prod.track_inventory && (
                                <>
                                  {' · '}
                                  {hasRecipes
                                    ? `${v.recipes.length} ${t('مكونات وصفة', 'recipe items')}`
                                    : `${t('خصم:', 'deduct:')} ${formatQty(v.stock_deduction_qty)} ${deductShort}`}
                                </>
                              )}
                              {varAvail && varAvail.stock_qty !== null
                                ? ` · ${t('الرصيد:', 'Stock:')} ${formatQty(varAvail.stock_qty)}`
                                : ''}
                            </div>
                          </div>

                          {mode === 'manager' && onToggleVariantAvailability ? (
                            <Switch
                              checked={vIsAvailable}
                              disabled={busySwitchKey === `var-${v.id}`}
                              label={vIsAvailable ? t('متاح', 'On') : t('موقوف', 'Off')}
                              onChange={(next) => void onToggleVariantAvailability(v.id, next)}
                            />
                          ) : (
                            <Badge tone={isAvail ? 'good' : 'bad'}>
                              {v.price}
                            </Badge>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Surface>

      {/* Simplified Category Modal */}
      <Dialog
        open={catModalOpen}
        onClose={() => setCatModalOpen(false)}
        title={editingCategory ? t('تعديل الفئة', 'Edit Category') : t('إضافة فئة جديدة', 'Add Category')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setCatModalOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingCat} onClick={() => void handleSaveCategory()}>
              {editingCategory ? t('حفظ التعديلات', 'Save Changes') : t('حفظ الفئة', 'Save Category')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          <p className="ids-muted" style={{ margin: 0, fontSize: 12.5 }}>
            {t(
              'اكتب اسم الفئة فقط للحفظ السريع، أو افتح الخيارات الإضافية للتخصيص.',
              'Just enter a category name to save quickly, or expand extra options.',
            )}
          </p>
          <Input
            label={t('اسم الفئة *', 'Category Name *')}
            placeholder={t('مثال: مشروبات ساخنة، عصائر، بقالة، ألبان...', 'e.g. Hot Drinks, Groceries...')}
            value={catName}
            onChange={(e) => setCatName(e.target.value)}
            autoFocus
          />

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
            <Switch
              checked={catAvailable}
              onChange={setCatAvailable}
              label={t('تفعيل الفئة في نقطة البيع', 'Available at POS')}
            />
            <Button
              size="compact"
              variant="ghost"
              onClick={() => setCatShowMore((prev) => !prev)}
            >
              {catShowMore
                ? t('إخفاء الخيارات الإضافية ▲', 'Hide Extra Options ▲')
                : t('خيارات إضافية (اختياري) ▼', 'Extra Options (Optional) ▼')}
            </Button>
          </div>

          {catShowMore && (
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
              <Input
                label={t('الاسم بالإنجليزية (اختياري)', 'English Name (Optional)')}
                value={catNameEn}
                onChange={(e) => setCatNameEn(e.target.value)}
                dir="ltr"
              />
              <Input
                label={t('وصف مختصر (اختياري)', 'Description (Optional)')}
                value={catDesc}
                onChange={(e) => setCatDesc(e.target.value)}
              />
              {mode === 'owner' && branches.length > 0 && (
                <div>
                  <div className="ids-field-label" style={{ marginBottom: 6 }}>
                    {t('الفروع المتاح بها الفئة (اتركه فارغاً لكل الفروع)', 'Branches (empty = all branches)')}
                  </div>
                  <div className="own-branch-checks">
                    {branches.map((br) => (
                      <label key={br.id} className="own-check-pill">
                        <input
                          type="checkbox"
                          checked={catBranches.includes(br.id)}
                          onChange={(e) =>
                            setCatBranches((prev) =>
                              e.target.checked ? [...prev, br.id] : prev.filter((id) => id !== br.id),
                            )
                          }
                        />
                        <span>{br.name}</span>
                      </label>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </Dialog>

      {/* Product Create/Edit Modal with Measurement Units, Shared Stock, and Variant Recipes */}
      <Dialog
        open={prodModalOpen}
        onClose={() => setProdModalOpen(false)}
        title={
          editingProduct
            ? t(`تعديل الصنف: ${editingProduct.name}`, `Edit Product: ${editingProduct.name}`)
            : t('إضافة منتج جديد', 'Add New Product')
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setProdModalOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingProd} onClick={() => void handleSaveProduct()}>
              {editingProduct ? t('حفظ التغييرات', 'Save Changes') : t('إضافة المنتج', 'Create Product')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid" style={{ maxHeight: '72vh', overflowY: 'auto', paddingInlineEnd: 4 }}>
          <Input
            label={t('اسم المنتج *', 'Product Name *')}
            value={prodName}
            onChange={(e) => setProdName(e.target.value)}
          />

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <Select
              label={t('الفئة', 'Category')}
              value={prodCategoryId}
              onChange={(e) => setProdCategoryId(e.target.value)}
              options={[
                { value: '', label: t('بدون فئة', 'No Category') },
                ...catalog.categories.map((c) => ({ value: String(c.id), label: c.name })),
              ]}
            />
            <Select
              label={t('وحدة قياس المخزون', 'Stock Unit')}
              value={prodStockUnit}
              onChange={(e) => setProdStockUnit(e.target.value)}
              options={unitOptions}
            />
          </div>

          <Input
            label={t('وصف الصنف (اختياري)', 'Description (Optional)')}
            value={prodDesc}
            onChange={(e) => setProdDesc(e.target.value)}
          />

          <div
            style={{
              display: 'grid',
              gap: 8,
              padding: 10,
              borderRadius: 10,
              border: '1px solid var(--ids-border)',
              background: 'var(--ids-raised)',
            }}
          >
            <Switch
              checked={prodAvailable}
              onChange={setProdAvailable}
              label={t('متاح للبيع', 'Available for Sale')}
            />
            <Switch
              checked={prodReqBarista}
              onChange={setProdReqBarista}
              label={t('يرسل لشاشة الباريستا / المطبخ', 'Send to Barista / Kitchen KDS')}
            />
            <Switch
              checked={prodTrackInventory}
              onChange={setProdTrackInventory}
              label={t('تتبع وخصم من المخزون عند البيع', 'Track & Deduct Inventory on Sale')}
            />
            <Switch
              checked={prodSellByWeight}
              onChange={setProdSellByWeight}
              label={t(
                'البيع بالوزن أو الكمية العشرية في الكاشير (مثل 0.25 كجم / 0.5 لتر)',
                'Sell by Weight / Decimal Quantity in POS (e.g. 0.25 kg)',
              )}
            />
            <Switch
              checked={prodUseVariants}
              onChange={setProdUseVariants}
              label={t('تفعيل الأحجام المتعددة (صغير / وسط / كبير...)', 'Enable Multiple Sizes / Variants')}
            />
            {prodUseVariants && (
              <Switch
                checked={prodSharedStock}
                onChange={setProdSharedStock}
                label={t(
                  'مخزون مشترك واحد لكل الأحجام (مثال: كمية بن بالكيلو تخصم لكل كوب حسب حجمه)',
                  'Shared Stock Across All Sizes (e.g. Beans in kg deducted per cup size)',
                )}
              />
            )}
          </div>

          {!prodUseVariants ? (
            <div
              style={{
                display: 'grid',
                gap: 10,
                padding: 12,
                borderRadius: 10,
                border: '1px solid var(--ids-border)',
              }}
            >
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                <Input
                  label={
                    prodSellByWeight
                      ? t(`سعر البيع لكل ${getUnitDef(prodStockUnit).label_ar}`, `Price per ${getUnitDef(prodStockUnit).label_en}`)
                      : t('سعر البيع', 'Selling Price')
                  }
                  type="number"
                  step="0.01"
                  value={prodPrice}
                  onChange={(e) => setProdPrice(e.target.value)}
                  dir="ltr"
                />
                <Input
                  label={t('التكلفة (اختياري)', 'Cost Price (Optional)')}
                  type="number"
                  step="0.01"
                  value={prodCostPrice}
                  onChange={(e) => setProdCostPrice(e.target.value)}
                  dir="ltr"
                />
              </div>

              {prodTrackInventory && (
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                  <Input
                    label={t('كمية الخصم لكل عملية بيع', 'Stock Deducted Per Sale')}
                    type="number"
                    step="any"
                    min="0.001"
                    value={singleDeductionQty}
                    onChange={(e) => setSingleDeductionQty(e.target.value)}
                    dir="ltr"
                  />
                  <Select
                    label={t('وحدة الخصم', 'Deduction Unit')}
                    value={singleDeductionUnit}
                    onChange={(e) => setSingleDeductionUnit(e.target.value)}
                    options={compatUnitOptions}
                  />
                </div>
              )}

              {prodTrackInventory && uniqueMaterials.length > 0 && (
                <div style={{ display: 'grid', gap: 8, marginTop: 4 }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <strong style={{ fontSize: 13 }}>
                      {t('وصفة مكونات من المواد الخام (اختياري)', 'Raw Material Recipe (Optional)')}
                    </strong>
                    <Button
                      size="compact"
                      variant="secondary"
                      icon="plus"
                      onClick={() => {
                        const firstMat = uniqueMaterials[0];
                        if (!firstMat) return;
                        setSingleRecipes((prev) => [
                          ...prev,
                          {
                            material_id: String(firstMat.material_id),
                            quantity: '1',
                            unit: firstMat.unit,
                          },
                        ]);
                      }}
                    >
                      {t('إضافة مكون', 'Add Ingredient')}
                    </Button>
                  </div>
                  {singleRecipes.map((rec, rIdx) => {
                    const mat = uniqueMaterials.find((m) => String(m.material_id) === rec.material_id);
                    const recUnits = compatibleUnits(mat?.unit ?? rec.unit);
                    return (
                      <div key={rIdx} style={{ display: 'grid', gridTemplateColumns: '1.4fr 0.7fr 0.9fr auto', gap: 6, alignItems: 'end' }}>
                        <Select
                          label={t('المادة الخام', 'Material')}
                          value={rec.material_id}
                          onChange={(e) => {
                            const nextMat = uniqueMaterials.find((m) => String(m.material_id) === e.target.value);
                            setSingleRecipes((prev) =>
                              prev.map((item, idx) =>
                                idx === rIdx
                                  ? { ...item, material_id: e.target.value, unit: nextMat?.unit ?? item.unit }
                                  : item,
                              ),
                            );
                          }}
                          options={uniqueMaterials.map((m) => ({
                            value: String(m.material_id),
                            label: `${m.name} (${unitShortLabel(m.unit, isAr)})`,
                          }))}
                        />
                        <Input
                          label={t('الكمية', 'Qty')}
                          type="number"
                          step="any"
                          value={rec.quantity}
                          onChange={(e) =>
                            setSingleRecipes((prev) =>
                              prev.map((item, idx) => (idx === rIdx ? { ...item, quantity: e.target.value } : item)),
                            )
                          }
                          dir="ltr"
                        />
                        <Select
                          label={t('الوحدة', 'Unit')}
                          value={rec.unit}
                          onChange={(e) =>
                            setSingleRecipes((prev) =>
                              prev.map((item, idx) => (idx === rIdx ? { ...item, unit: e.target.value } : item)),
                            )
                          }
                          options={recUnits.map((u) => ({
                            value: u.code,
                            label: isAr ? u.symbol_ar : u.symbol_en,
                          }))}
                        />
                        <Button
                          size="compact"
                          variant="danger"
                          icon="trash"
                          onClick={() => setSingleRecipes((prev) => prev.filter((_, idx) => idx !== rIdx))}
                        >
                          {t('حذف', 'Del')}
                        </Button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          ) : (
            <div style={{ display: 'grid', gap: 10 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <strong>{t('الأحجام، الأسعار، وحسبة خصم المخزون', 'Variants, Prices & Stock Deduction')}</strong>
                <Button
                  size="compact"
                  variant="secondary"
                  icon="plus"
                  onClick={() =>
                    setProdVariants((prev) => [
                      ...prev,
                      {
                        size: '',
                        price: '0',
                        cost_price: '',
                        stock_deduction_qty: '1',
                        stock_deduction_unit: compatibleProdUnits[0]?.code ?? prodStockUnit,
                        recipes: [],
                      },
                    ])
                  }
                >
                  {t('حجم جديد', 'Add Size')}
                </Button>
              </div>

              {prodVariants.map((v, vIdx) => (
                <div
                  key={vIdx}
                  style={{
                    padding: 10,
                    borderRadius: 10,
                    border: '1px solid var(--ids-border)',
                    background: 'var(--ids-raised)',
                    display: 'grid',
                    gap: 8,
                  }}
                >
                  <div style={{ display: 'grid', gridTemplateColumns: '1.2fr 0.9fr 0.9fr auto', gap: 8, alignItems: 'end' }}>
                    <Input
                      label={t('اسم الحجم', 'Size Name')}
                      placeholder={t('صغير / كبير / علبة...', 'Small / Large...')}
                      value={v.size}
                      onChange={(e) =>
                        setProdVariants((prev) =>
                          prev.map((item, i) => (i === vIdx ? { ...item, size: e.target.value } : item)),
                        )
                      }
                    />
                    <Input
                      label={t('السعر', 'Price')}
                      type="number"
                      step="0.01"
                      value={v.price}
                      onChange={(e) =>
                        setProdVariants((prev) =>
                          prev.map((item, i) => (i === vIdx ? { ...item, price: e.target.value } : item)),
                        )
                      }
                      dir="ltr"
                    />
                    <Input
                      label={t('التكلفة', 'Cost')}
                      type="number"
                      step="0.01"
                      value={v.cost_price}
                      onChange={(e) =>
                        setProdVariants((prev) =>
                          prev.map((item, i) => (i === vIdx ? { ...item, cost_price: e.target.value } : item)),
                        )
                      }
                      dir="ltr"
                    />
                    {prodVariants.length > 1 && (
                      <Button
                        size="compact"
                        variant="danger"
                        icon="trash"
                        onClick={() => setProdVariants((prev) => prev.filter((_, i) => i !== vIdx))}
                      >
                        {t('حذف', 'Del')}
                      </Button>
                    )}
                  </div>

                  {prodTrackInventory && (
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                      <Input
                        label={t('الكمية المخصومة عند بيع هذا الحجم', 'Qty Deducted on Sale')}
                        type="number"
                        step="any"
                        min="0.001"
                        value={v.stock_deduction_qty}
                        onChange={(e) =>
                          setProdVariants((prev) =>
                            prev.map((item, i) =>
                              i === vIdx ? { ...item, stock_deduction_qty: e.target.value } : item,
                            ),
                          )
                        }
                        dir="ltr"
                      />
                      <Select
                        label={t('وحدة الخصم (مثال: جم بدلاً من كجم)', 'Deduction Unit (e.g. g vs kg)')}
                        value={v.stock_deduction_unit}
                        onChange={(e) =>
                          setProdVariants((prev) =>
                            prev.map((item, i) =>
                              i === vIdx ? { ...item, stock_deduction_unit: e.target.value } : item,
                            ),
                          )
                        }
                        options={compatUnitOptions}
                      />
                    </div>
                  )}

                  {prodTrackInventory && uniqueMaterials.length > 0 && (
                    <div style={{ display: 'grid', gap: 6 }}>
                      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                        <span className="ids-muted" style={{ fontSize: 12 }}>
                          {t('مكونات وصفة هذا الحجم من المواد الخام:', 'Raw material recipe for this size:')}
                        </span>
                        <Button
                          size="compact"
                          variant="ghost"
                          icon="plus"
                          onClick={() => {
                            const firstMat = uniqueMaterials[0];
                            if (!firstMat) return;
                            setProdVariants((prev) =>
                              prev.map((item, i) =>
                                i === vIdx
                                  ? {
                                      ...item,
                                      recipes: [
                                        ...item.recipes,
                                        {
                                          material_id: String(firstMat.material_id),
                                          quantity: '1',
                                          unit: firstMat.unit,
                                        },
                                      ],
                                    }
                                  : item,
                              ),
                            );
                          }}
                        >
                          {t('إضافة مكون', 'Add Ingredient')}
                        </Button>
                      </div>
                      {v.recipes.map((rec, rIdx) => {
                        const mat = uniqueMaterials.find((m) => String(m.material_id) === rec.material_id);
                        const recUnits = compatibleUnits(mat?.unit ?? rec.unit);
                        return (
                          <div
                            key={rIdx}
                            style={{ display: 'grid', gridTemplateColumns: '1.4fr 0.7fr 0.9fr auto', gap: 6, alignItems: 'end' }}
                          >
                            <Select
                              label={t('المادة الخام', 'Material')}
                              value={rec.material_id}
                              onChange={(e) => {
                                const nextMat = uniqueMaterials.find(
                                  (m) => String(m.material_id) === e.target.value,
                                );
                                setProdVariants((prev) =>
                                  prev.map((item, i) =>
                                    i === vIdx
                                      ? {
                                          ...item,
                                          recipes: item.recipes.map((r, ri) =>
                                            ri === rIdx
                                              ? {
                                                  ...r,
                                                  material_id: e.target.value,
                                                  unit: nextMat?.unit ?? r.unit,
                                                }
                                              : r,
                                          ),
                                        }
                                      : item,
                                  ),
                                );
                              }}
                              options={uniqueMaterials.map((m) => ({
                                value: String(m.material_id),
                                label: `${m.name} (${unitShortLabel(m.unit, isAr)})`,
                              }))}
                            />
                            <Input
                              label={t('الكمية', 'Qty')}
                              type="number"
                              step="any"
                              value={rec.quantity}
                              onChange={(e) =>
                                setProdVariants((prev) =>
                                  prev.map((item, i) =>
                                    i === vIdx
                                      ? {
                                          ...item,
                                          recipes: item.recipes.map((r, ri) =>
                                            ri === rIdx ? { ...r, quantity: e.target.value } : r,
                                          ),
                                        }
                                      : item,
                                  ),
                                )
                              }
                              dir="ltr"
                            />
                            <Select
                              label={t('الوحدة', 'Unit')}
                              value={rec.unit}
                              onChange={(e) =>
                                setProdVariants((prev) =>
                                  prev.map((item, i) =>
                                    i === vIdx
                                      ? {
                                          ...item,
                                          recipes: item.recipes.map((r, ri) =>
                                            ri === rIdx ? { ...r, unit: e.target.value } : r,
                                          ),
                                        }
                                      : item,
                                  ),
                                )
                              }
                              options={recUnits.map((u) => ({
                                value: u.code,
                                label: isAr ? u.symbol_ar : u.symbol_en,
                              }))}
                            />
                            <Button
                              size="compact"
                              variant="danger"
                              icon="trash"
                              onClick={() =>
                                setProdVariants((prev) =>
                                  prev.map((item, i) =>
                                    i === vIdx
                                      ? { ...item, recipes: item.recipes.filter((_, ri) => ri !== rIdx) }
                                      : item,
                                  ),
                                )
                              }
                            >
                              {t('حذف', 'Del')}
                            </Button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}

          {mode === 'owner' && branches.length > 0 && (
            <div>
              <div className="ids-field-label" style={{ marginBottom: 6 }}>
                {t('نطاق الفروع (اتركه فارغاً لتوفيره بكل الفروع)', 'Branches (empty = all branches)')}
              </div>
              <div className="own-branch-checks">
                {branches.map((br) => (
                  <label key={br.id} className="own-check-pill">
                    <input
                      type="checkbox"
                      checked={prodBranches.includes(br.id)}
                      onChange={(e) =>
                        setProdBranches((prev) =>
                          e.target.checked ? [...prev, br.id] : prev.filter((id) => id !== br.id),
                        )
                      }
                    />
                    <span>{br.name}</span>
                  </label>
                ))}
              </div>
            </div>
          )}
        </div>
      </Dialog>

      {/* Delete Category Confirm */}
      <Dialog
        open={Boolean(deleteCatTarget)}
        onClose={() => setDeleteCatTarget(null)}
        title={t('تأكيد حذف الفئة', 'Delete Category')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteCatTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={deletingCat} onClick={() => void handleConfirmDeleteCategory()}>
              {t('تأكيد الحذف', 'Confirm Delete')}
            </Button>
          </>
        }
      >
        {deleteCatTarget && (
          <Alert tone="bad">
            {t(
              mode === 'owner'
                ? `هل تريد حذف الفئة "${deleteCatTarget.name}" نهائياً من النظام؟`
                : `هل تريد حذف/إزالة الفئة "${deleteCatTarget.name}" من هذا الفرع؟`,
              `Delete category "${deleteCatTarget.name}"?`,
            )}
          </Alert>
        )}
      </Dialog>

      {/* Delete Product Confirm */}
      <Dialog
        open={Boolean(deleteProdTarget)}
        onClose={() => setDeleteProdTarget(null)}
        title={t('تأكيد حذف الصنف', 'Delete Product')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteProdTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={deletingProd} onClick={() => void handleConfirmDeleteProduct()}>
              {t('تأكيد الحذف', 'Confirm Delete')}
            </Button>
          </>
        }
      >
        {deleteProdTarget && (
          <Alert tone="bad">
            {t(
              mode === 'owner'
                ? `هل تريد حذف الصنف "${deleteProdTarget.name}" نهائياً؟`
                : `هل تريد حذف/إزالة الصنف "${deleteProdTarget.name}" من هذا الفرع؟`,
              `Delete product "${deleteProdTarget.name}"?`,
            )}
          </Alert>
        )}
      </Dialog>
    </div>
  );
}
