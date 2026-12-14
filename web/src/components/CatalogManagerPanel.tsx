import { useCallback, useEffect, useMemo, useState } from 'react';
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
  type ModifierGroup,
  type OwnerBranch,
  type OwnerCatalog,
  type OwnerCategory,
  type OwnerProduct,
  type VariantRecipeInput,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import {
  compatibleUnits,
  convertUnitQty,
  formatQty,
  getUnitDef,
  MEASUREMENT_UNITS,
  unitShortLabel,
} from '../lib/units';
import { ModifiersManagerSection } from './ModifiersManagerSection';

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

  const [catalogSubTab, setCatalogSubTab] = useState<'catalog' | 'modifiers'>('catalog');
  const [modifierGroups, setModifierGroups] = useState<ModifierGroup[]>([]);
  const [localExtraMaterials, setLocalExtraMaterials] = useState<MaterialStockItem[]>([]);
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
  const [catModGroups, setCatModGroups] = useState<number[]>([]);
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
  const [prodStockMode, setProdStockMode] = useState<'none' | 'direct' | 'recipe'>('direct');
  const [customSingleDeduction, setCustomSingleDeduction] = useState(false);
  const [activeRecipeVariantIdx, setActiveRecipeVariantIdx] = useState(0);
  const [prodStockUnit, setProdStockUnit] = useState('piece');
  const [prodSellByWeight, setProdSellByWeight] = useState(false);
  const [prodSharedStock, setProdSharedStock] = useState(false);
  const [prodBranches, setProdBranches] = useState<number[]>([]);
  const [prodModGroups, setProdModGroups] = useState<number[]>([]);
  const [prodVariants, setProdVariants] = useState<VariantDraftRow[]>([]);
  const [singleDeductionQty, setSingleDeductionQty] = useState('1');
  const [singleDeductionUnit, setSingleDeductionUnit] = useState('piece');
  const [singleRecipes, setSingleRecipes] = useState<RecipeDraftRow[]>([]);
  const [savingProd, setSavingProd] = useState(false);
  const [deleteProdTarget, setDeleteProdTarget] = useState<OwnerProduct | null>(null);
  const [deletingProd, setDeletingProd] = useState(false);

  // Inline Quick Raw Material Creator (inside Product Modal so ingredients are frictionless)
  const [quickMatOpen, setQuickMatOpen] = useState(false);
  const [quickMatTargetVariantIdx, setQuickMatTargetVariantIdx] = useState<number | 'single'>('single');
  const [quickMatName, setQuickMatName] = useState('');
  const [quickMatUnit, setQuickMatUnit] = useState('kg');
  const [quickMatCost, setQuickMatCost] = useState('0');
  const [quickMatQty, setQuickMatQty] = useState('0');
  const [savingQuickMat, setSavingQuickMat] = useState(false);

  const loadModifiers = useCallback(async () => {
    try {
      const list =
        mode === 'owner'
          ? await apiClient.getOwnerModifiers()
          : await apiClient.getManagerModifiers(branchId);
      setModifierGroups(list);
    } catch {
      // ignore background fetch errors; main reload surfaces errors
    }
  }, [mode, branchId]);

  useEffect(() => {
    void loadModifiers();
  }, [loadModifiers, catalog]);

  const handleReloadAll = useCallback(async () => {
    await onReload();
    await loadModifiers();
  }, [onReload, loadModifiers]);

  // Deduplicated unique materials list (one entry per material_id)
  const uniqueMaterials = useMemo(() => {
    const map = new Map<number, MaterialStockItem>();
    for (const m of [...materials, ...localExtraMaterials]) {
      if (!map.has(m.material_id)) {
        map.set(m.material_id, m);
      }
    }
    return Array.from(map.values());
  }, [materials, localExtraMaterials]);

  function estimateRecipeCost(recipes: RecipeDraftRow[]): number | null {
    if (recipes.length === 0) return null;
    let total = 0;
    let any = false;
    for (const r of recipes) {
      const qty = Number(r.quantity);
      if (!(qty > 0)) continue;
      const mat = uniqueMaterials.find((m) => String(m.material_id) === r.material_id);
      const unitCost = Number(mat?.cost_per_unit ?? 0);
      if (!mat || !(unitCost > 0)) continue;
      const converted = convertUnitQty(qty, r.unit, mat.unit);
      if (converted != null) {
        total += converted * unitCost;
        any = true;
      }
    }
    return any ? Math.round(total * 100) / 100 : null;
  }

  function estimateRecipeRowServings(rec: RecipeDraftRow): number | null {
    const qty = Number(rec.quantity);
    if (!(qty > 0)) return null;
    const mat = uniqueMaterials.find((m) => String(m.material_id) === rec.material_id);
    if (!mat) return null;
    const neededInMat = convertUnitQty(qty, rec.unit, mat.unit);
    if (neededInMat == null || !(neededInMat > 0)) return null;
    return Math.floor(Math.max(0, mat.quantity) / neededInMat);
  }

  function estimateRecipeCapacity(recipes: RecipeDraftRow[]): {
    maxServings: number | null;
    limitingName: string | null;
  } {
    let minSrv: number | null = null;
    let limitName: string | null = null;
    for (const r of recipes) {
      const srv = estimateRecipeRowServings(r);
      if (srv === null) continue;
      const mat = uniqueMaterials.find((m) => String(m.material_id) === r.material_id);
      if (minSrv === null || srv < minSrv) {
        minSrv = srv;
        limitName = mat?.name ?? null;
      }
    }
    return { maxServings: minSrv, limitingName: limitName };
  }

  async function handleSaveQuickMaterial() {
    const clean = quickMatName.trim();
    if (!clean) {
      pushToast(t('اكتب اسم المادة الخام أولاً', 'Enter material name first'), 'warn');
      return;
    }
    setSavingQuickMat(true);
    try {
      const payload = {
        name: clean,
        unit: quickMatUnit,
        cost_per_unit: quickMatCost.trim() || '0',
        min_stock_level: '0',
        initial_quantity: quickMatQty.trim() || '0',
        is_active: true,
      };
      const created =
        mode === 'owner'
          ? await apiClient.createOwnerMaterial({
              ...payload,
              branch_id: branchId ?? branches[0]?.id ?? null,
            })
          : await apiClient.createManagerMaterial({
              ...payload,
              branch_id: branchId,
            });
      setLocalExtraMaterials((prev) => [...prev, created]);
      const defaultRecUnit = compatibleUnits(created.unit)[0]?.code ?? created.unit;
      if (quickMatTargetVariantIdx === 'single') {
        setSingleRecipes((prev) => [
          ...prev,
          { material_id: String(created.material_id), quantity: '1', unit: defaultRecUnit },
        ]);
      } else {
        const vIdx = quickMatTargetVariantIdx;
        setProdVariants((prev) =>
          prev.map((v, idx) =>
            idx === vIdx
              ? {
                  ...v,
                  recipes: [
                    ...v.recipes,
                    { material_id: String(created.material_id), quantity: '1', unit: defaultRecUnit },
                  ],
                }
              : v,
          ),
        );
      }
      setQuickMatOpen(false);
      setQuickMatName('');
      pushToast(t(`تمت إضافة "${created.name}" للمكونات والمخزون`, `Added "${created.name}"`), 'good');
      await onReload();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر إضافة المادة الخام', 'Failed to create material'),
        'bad',
      );
    } finally {
      setSavingQuickMat(false);
    }
  }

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
    setCatModGroups([]);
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
    const modIds = cat.modifier_group_ids ?? [];
    setCatModGroups(modIds);
    setCatShowMore(Boolean(cat.name_en || cat.description || cat.branch_ids.length > 0 || modIds.length > 0));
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
          modifier_group_ids: catModGroups,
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
          modifier_group_ids: catModGroups,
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
      await handleReloadAll();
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
      await handleReloadAll();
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
    setProdStockMode('direct');
    setCustomSingleDeduction(false);
    setActiveRecipeVariantIdx(0);
    setProdStockUnit('piece');
    setProdSellByWeight(false);
    setProdSharedStock(false);
    setProdBranches(mode === 'owner' && branchId ? [branchId] : []);
    setProdModGroups([]);
    setQuickMatOpen(false);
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
    const hasAnyRecipes = p.variants.some((v) => (v.recipes?.length ?? 0) > 0);
    setProdStockMode(!(p.track_inventory ?? true) ? 'none' : hasAnyRecipes ? 'recipe' : 'direct');
    setActiveRecipeVariantIdx(0);
    setProdStockUnit(unitCode);
    setProdSellByWeight(p.sell_by_weight ?? false);
    setProdSharedStock(p.shared_product_stock ?? false);
    setProdBranches(p.branch_ids);
    setProdModGroups(p.modifier_group_ids ?? []);
    setQuickMatOpen(false);

    const firstVar = p.variants[0];
    setCustomSingleDeduction(
      Boolean(
        firstVar &&
          (firstVar.stock_deduction_qty !== 1 ||
            (firstVar.stock_deduction_unit && firstVar.stock_deduction_unit !== unitCode)),
      ),
    );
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

    const isRecipeMode = prodStockMode === 'recipe';
    const isDirectMode = prodStockMode === 'direct';
    const resolvedTrackInventory = prodStockMode !== 'none';
    const resolvedStockUnit = isRecipeMode ? 'cup' : prodStockUnit;
    const resolvedSellByWeight = isDirectMode ? prodSellByWeight : false;
    const resolvedSharedStock = isDirectMode && prodUseVariants ? prodSharedStock : false;

    if (isRecipeMode) {
      const hasAnyValidRecipe = prodUseVariants
        ? prodVariants.some((v) => toRecipeInputs(v.recipes).length > 0)
        : toRecipeInputs(singleRecipes).length > 0;
      if (!hasAnyValidRecipe) {
        pushToast(
          t(
            'أضف مكوّناً خاماً واحداً على الأقل للوصفة أو غيّر الوضع إلى "رصيد مباشر" أو "بدون تتبع"',
            'Add at least one raw ingredient or switch stock mode',
          ),
          'warn',
        );
        return;
      }
    }

    const validVariants = prodUseVariants
      ? prodVariants
          .filter((v) => v.size.trim())
          .map((v) => ({
            id: v.id ?? null,
            size: v.size.trim(),
            price: v.price || '0',
            cost_price: v.cost_price.trim() || null,
            stock_deduction_qty: isDirectMode && Number(v.stock_deduction_qty) > 0 ? v.stock_deduction_qty : '1',
            stock_deduction_unit: isDirectMode ? (v.stock_deduction_unit || resolvedStockUnit) : resolvedStockUnit,
            recipes: isRecipeMode ? toRecipeInputs(v.recipes) : [],
          }))
      : [
          {
            id: editingProduct?.variants[0]?.id ?? null,
            size: 'قياسي',
            price: prodPrice || '0',
            cost_price: prodCostPrice.trim() || null,
            stock_deduction_qty:
              isDirectMode && customSingleDeduction && Number(singleDeductionQty) > 0
                ? singleDeductionQty
                : '1',
            stock_deduction_unit:
              isDirectMode && customSingleDeduction
                ? (singleDeductionUnit || resolvedStockUnit)
                : resolvedStockUnit,
            recipes: isRecipeMode ? toRecipeInputs(singleRecipes) : [],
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
        stock_unit: resolvedStockUnit,
        track_inventory: resolvedTrackInventory,
        sell_by_weight: resolvedSellByWeight,
        shared_product_stock: resolvedSharedStock,
        modifier_group_ids: prodModGroups,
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
      await handleReloadAll();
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
      await handleReloadAll();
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
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
        <Button
          size="compact"
          variant={catalogSubTab === 'catalog' ? 'primary' : 'secondary'}
          icon="coffee"
          onClick={() => setCatalogSubTab('catalog')}
        >
          {t('الفئات والمنتجات', 'Categories & Products')} ({catalog.products.length})
        </Button>
        <Button
          size="compact"
          variant={catalogSubTab === 'modifiers' ? 'primary' : 'secondary'}
          icon="plus"
          onClick={() => setCatalogSubTab('modifiers')}
        >
          {t('الإضافات الاختيارية', 'Add-ons & Modifiers')} ({modifierGroups.length})
        </Button>
      </div>

      {catalogSubTab === 'modifiers' ? (
        <ModifiersManagerSection
          mode={mode}
          branchId={branchId}
          categories={catalog.categories}
          products={catalog.products}
          materials={uniqueMaterials}
          groups={modifierGroups}
          onReload={handleReloadAll}
        />
      ) : (
        <>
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
                        {(cat.modifier_group_ids?.length ?? 0) > 0
                          ? ` · ${cat.modifier_group_ids!.length} ${t('إضافات', 'add-ons')}`
                          : ''}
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
                        {(prod.modifier_group_ids?.length ?? 0) > 0 && (
                          <Badge tone="info">
                            {prod.modifier_group_ids!.length} {t('مجموعة إضافات', 'add-ons')}
                          </Badge>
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
        </>
      )}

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
              {modifierGroups.length > 0 && (
                <div>
                  <div className="ids-field-label" style={{ marginBottom: 6 }}>
                    {t('مجموعات الإضافات المطبقة على كل أصناف الفئة', 'Add-on Groups for Category')}
                  </div>
                  <div className="own-branch-checks">
                    {modifierGroups.map((mg) => (
                      <label key={mg.id} className="own-check-pill">
                        <input
                          type="checkbox"
                          checked={catModGroups.includes(mg.id)}
                          onChange={(e) =>
                            setCatModGroups((prev) =>
                              e.target.checked ? [...prev, mg.id] : prev.filter((id) => id !== mg.id),
                            )
                          }
                        />
                        <span>{mg.name}</span>
                      </label>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </Dialog>

      {/* Product Create/Edit Modal (Landscape 2-Column with 3-Mode Guided Stock & Recipe Builder) */}
      <Dialog
        open={prodModalOpen}
        onClose={() => setProdModalOpen(false)}
        size="xl"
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
        {(() => {
          const safeVarIdx = Math.min(activeRecipeVariantIdx, Math.max(0, prodVariants.length - 1));
          const activeVariant = prodVariants[safeVarIdx];
          const activeRecipes = prodUseVariants ? (activeVariant?.recipes ?? []) : singleRecipes;
          const activeRecipeTarget: 'single' | number = prodUseVariants ? safeVarIdx : 'single';
          const estActiveCost = estimateRecipeCost(activeRecipes);
          const capacityInfo = estimateRecipeCapacity(activeRecipes);

          function updateActiveRecipes(updater: (prev: RecipeDraftRow[]) => RecipeDraftRow[]) {
            if (prodUseVariants) {
              setProdVariants((prev) =>
                prev.map((item, idx) =>
                  idx === safeVarIdx ? { ...item, recipes: updater(item.recipes) } : item,
                ),
              );
            } else {
              setSingleRecipes(updater);
            }
          }

          return (
            <div className="ids-dialog-split">
              {/* Column 1: Basic Info, Sizes/Pricing, Add-ons & Branches */}
              <div style={{ display: 'grid', gap: 12 }}>
                <div className="ids-form-2">
                  <Input
                    label={t('اسم المنتج *', 'Product Name *')}
                    placeholder={t('مثال: فلات وايت، شاي بالنعناع...', 'e.g. Flat White, Tea...')}
                    value={prodName}
                    onChange={(e) => setProdName(e.target.value)}
                  />
                  <Select
                    label={t('الفئة', 'Category')}
                    value={prodCategoryId}
                    onChange={(e) => setProdCategoryId(e.target.value)}
                    options={[
                      { value: '', label: t('بدون فئة', 'No Category') },
                      ...catalog.categories.map((c) => ({ value: String(c.id), label: c.name })),
                    ]}
                  />
                </div>

                <Input
                  label={t('وصف الصنف (اختياري)', 'Description (Optional)')}
                  value={prodDesc}
                  onChange={(e) => setProdDesc(e.target.value)}
                />

                <div
                  style={{
                    display: 'flex',
                    flexWrap: 'wrap',
                    gap: 14,
                    padding: '10px 12px',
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
                    label={t('يرسل لشاشة الباريستا / المطبخ', 'Send to Kitchen / Barista')}
                  />
                </div>

                {/* Single vs Multi Size Switcher */}
                <div style={{ display: 'grid', gap: 10, padding: 12, borderRadius: 10, border: '1px solid var(--ids-border)' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                    <strong style={{ fontSize: 13.5 }}>{t('الأحجام والأسعار', 'Sizes & Pricing')}</strong>
                    <div className="ids-tabs">
                      <Button
                        size="compact"
                        variant={!prodUseVariants ? 'primary' : 'secondary'}
                        onClick={() => setProdUseVariants(false)}
                      >
                        {t('حجم واحد قياسي', 'Single Size')}
                      </Button>
                      <Button
                        size="compact"
                        variant={prodUseVariants ? 'primary' : 'secondary'}
                        onClick={() => setProdUseVariants(true)}
                      >
                        {t('أحجام متعددة', 'Multiple Sizes')}
                      </Button>
                    </div>
                  </div>

                  {!prodUseVariants ? (
                    <div className="ids-form-2">
                      <Input
                        label={
                          prodStockMode === 'direct' && prodSellByWeight
                            ? t(`سعر البيع لكل ${getUnitDef(prodStockUnit).label_ar}`, `Price per ${getUnitDef(prodStockUnit).label_en}`)
                            : t('سعر البيع', 'Selling Price')
                        }
                        type="number"
                        step="0.01"
                        value={prodPrice}
                        onChange={(e) => setProdPrice(e.target.value)}
                        dir="ltr"
                      />
                      <div>
                        <Input
                          label={t('التكلفة (اختياري)', 'Cost Price (Optional)')}
                          type="number"
                          step="0.01"
                          value={prodCostPrice}
                          onChange={(e) => setProdCostPrice(e.target.value)}
                          dir="ltr"
                        />
                        {prodStockMode === 'recipe' && estActiveCost !== null && (
                          <button
                            type="button"
                            className="ids-link-btn"
                            style={{ fontSize: 11, marginTop: 4 }}
                            onClick={() => setProdCostPrice(estActiveCost.toFixed(2))}
                          >
                            {t(`استخدام تكلفة المكونات (${estActiveCost.toFixed(2)})`, `Apply recipe cost (${estActiveCost.toFixed(2)})`)}
                          </button>
                        )}
                      </div>
                    </div>
                  ) : (
                    <div style={{ display: 'grid', gap: 8 }}>
                      {prodVariants.map((v, vIdx) => (
                        <div
                          key={vIdx}
                          style={{
                            display: 'grid',
                            gridTemplateColumns: '1.2fr 0.9fr 0.9fr auto',
                            gap: 8,
                            alignItems: 'end',
                            padding: 8,
                            borderRadius: 8,
                            background: 'var(--ids-raised)',
                            border: '1px solid var(--ids-border)',
                          }}
                        >
                          <Input
                            label={t('الحجم', 'Size')}
                            placeholder={t('صغير / كبير...', 'Small / Large...')}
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
                      ))}
                      <div>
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
                          {t('إضافة حجم جديد', 'Add Size')}
                        </Button>
                      </div>
                    </div>
                  )}
                </div>

                {modifierGroups.length > 0 && (
                  <div>
                    <div className="ids-field-label" style={{ marginBottom: 6 }}>
                      {t('مجموعات الإضافات المرتبطة (اختياري)', 'Attached Add-ons (Optional)')}
                    </div>
                    <div className="own-branch-checks">
                      {modifierGroups.map((mg) => {
                        const inherited = prodCategoryId
                          ? mg.category_ids.includes(Number(prodCategoryId))
                          : false;
                        const checked = inherited || prodModGroups.includes(mg.id);
                        return (
                          <label key={mg.id} className="own-check-pill">
                            <input
                              type="checkbox"
                              checked={checked}
                              disabled={inherited}
                              onChange={(e) =>
                                setProdModGroups((prev) =>
                                  e.target.checked ? [...prev, mg.id] : prev.filter((id) => id !== mg.id),
                                )
                              }
                            />
                            <span>
                              {mg.name}
                              {inherited ? ` (${t('من الفئة', 'Category')})` : ''}
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  </div>
                )}

                {mode === 'owner' && branches.length > 0 && (
                  <div>
                    <div className="ids-field-label" style={{ marginBottom: 6 }}>
                      {t('نطاق الفروع (اتركه فارغاً لكل الفروع)', 'Branches (empty = all)')}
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

              {/* Column 2: 3-Mode Guided Stock & Ingredients Builder */}
              <div style={{ display: 'grid', gap: 12 }}>
                <div style={{ display: 'grid', gap: 8, padding: 12, borderRadius: 10, border: '1px solid var(--ids-border)' }}>
                  <strong style={{ fontSize: 13.5 }}>
                    {t('طريقة حساب المخزون عند البيع', 'Inventory & Deduction Mode')}
                  </strong>
                  <div className="ids-tabs">
                    <Button
                      size="compact"
                      variant={prodStockMode === 'direct' ? 'primary' : 'secondary'}
                      onClick={() => setProdStockMode('direct')}
                    >
                      {t('رصيد مباشر', 'Direct Stock')}
                    </Button>
                    <Button
                      size="compact"
                      variant={prodStockMode === 'recipe' ? 'primary' : 'secondary'}
                      onClick={() => setProdStockMode('recipe')}
                    >
                      {t('مكونات خام (وصفة)', 'Ingredients (Recipe)')}
                    </Button>
                    <Button
                      size="compact"
                      variant={prodStockMode === 'none' ? 'primary' : 'secondary'}
                      onClick={() => setProdStockMode('none')}
                    >
                      {t('بدون تتبع', 'No Tracking')}
                    </Button>
                  </div>

                  {prodStockMode === 'none' && (
                    <Alert tone="info">
                      {t(
                        'لا يتم خصم أي رصيد من المخزون عند بيع هذا الصنف (مناسب للإضافات الخدمية أو الأصناف المفتوحة).',
                        'No inventory is tracked or deducted when selling this item.',
                      )}
                    </Alert>
                  )}

                  {prodStockMode === 'direct' && (
                    <div style={{ display: 'grid', gap: 10, marginTop: 4 }}>
                      <p className="ids-muted" style={{ margin: 0, fontSize: 12 }}>
                        {t(
                          'مناسب للمنتجات الجاهزة (علبة/قطعة) أو البيع بالوزن أو بُن يُخزَّن بالكيلو ويُخصم بالجرام.',
                          'For ready items (pack/bottle), weight sales (kg), or shared bulk stock deducted per size.',
                        )}
                      </p>
                      <Alert tone="info">
                        {t(
                          'إذا كان هناك مستلزم يشترك فيه أكثر من صنف (مثل الكوب الورقي)، لا تكتب رصيده هنا لكل صنف؛ أضفه مرة واحدة كمادة خام من «المخزون ← المواد الخام» ثم اربطه بالأصناف، أو اختر «مكونات خام (وصفة)» وأضفه كمكوّن بكمية 1 قطعة.',
                          'If multiple items share one consumable (such as a paper cup), do not enter its stock here for every product; create it once under Inventory -> Raw Materials and link it to items, or switch to Ingredients (Recipe) and add 1 piece.',
                        )}
                      </Alert>
                      <Select
                        label={t('وحدة تخزين الصنف في المخزون', 'Inventory Storage Unit')}
                        value={prodStockUnit}
                        onChange={(e) => setProdStockUnit(e.target.value)}
                        options={unitOptions}
                      />

                      <div style={{ display: 'grid', gap: 6, padding: 10, borderRadius: 8, background: 'var(--ids-raised)', border: '1px solid var(--ids-border)' }}>
                        <Switch
                          checked={prodSellByWeight}
                          onChange={setProdSellByWeight}
                          label={t('البيع بالوزن أو الكمية العشرية في الكاشير (مثل 0.25 كجم)', 'Sell by Weight / Decimal in POS')}
                        />
                        {prodUseVariants && (
                          <Switch
                            checked={prodSharedStock}
                            onChange={setProdSharedStock}
                            label={t('مخزون مشترك واحد لكل الأحجام (مثال: بُن بالكيلو لكل الأكواب)', 'Shared Stock Pool Across All Sizes')}
                          />
                        )}
                        {!prodUseVariants && (
                          <Switch
                            checked={customSingleDeduction}
                            onChange={setCustomSingleDeduction}
                            label={t('تخصيص كمية/وحدة خصم مختلفة لكل بيعة', 'Use Custom Deduction Qty/Unit per Sale')}
                          />
                        )}
                      </div>

                      {!prodUseVariants && customSingleDeduction && (
                        <div className="ids-form-2">
                          <Input
                            label={t('كمية الخصم لكل عملية بيع', 'Qty Deducted per Sale')}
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

                      {prodUseVariants && (
                        <div style={{ display: 'grid', gap: 8 }}>
                          <div className="ids-field-label">
                            {t('الكمية المخصومة من المخزون عند بيع كل حجم:', 'Deduction from stock per size:')}
                          </div>
                          {prodVariants.map((v, vIdx) => (
                            <div
                              key={vIdx}
                              style={{
                                display: 'grid',
                                gridTemplateColumns: '0.9fr 0.8fr 1fr',
                                gap: 8,
                                alignItems: 'end',
                              }}
                            >
                              <div style={{ fontSize: 13, fontWeight: 600, paddingBottom: 8 }}>
                                {v.size.trim() || `#${vIdx + 1}`}
                              </div>
                              <Input
                                label={t('الكمية', 'Qty')}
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
                                label={t('وحدة الخصم', 'Unit')}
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
                          ))}
                        </div>
                      )}
                    </div>
                  )}

                  {prodStockMode === 'recipe' && (
                    <div style={{ display: 'grid', gap: 10, marginTop: 4 }}>
                      <p className="ids-muted" style={{ margin: 0, fontSize: 12 }}>
                        {t(
                          'مثال (فلات وايت): أضف 18 جم بُن + 180 مل حليب. يخصم النظام المواد الخام تلقائياً ويحسب لك كم كوب متاح للبيع.',
                          'Example (Flat White): add 18g beans + 180ml milk. Stock and available cups calculate automatically.',
                        )}
                      </p>
                      <p className="ids-muted" style={{ margin: 0, fontSize: 12 }}>
                        {t(
                          'يمكنك إضافة المستلزمات المشتركة مثل الكوب الورقي كمكوّن بكمية 1 قطعة لكل بيعة، وسيُخصم من رصيد واحد مشترك بين جميع الأصناف.',
                          'You can also add shared consumables like a paper cup as a 1-piece ingredient per sale so it deducts from one shared pool across all products.',
                        )}
                      </p>

                      {prodUseVariants && prodVariants.length > 0 && (
                        <div className="ids-tabs">
                          {prodVariants.map((v, vIdx) => (
                            <Button
                              key={vIdx}
                              size="compact"
                              variant={safeVarIdx === vIdx ? 'primary' : 'secondary'}
                              onClick={() => {
                                setActiveRecipeVariantIdx(vIdx);
                                setQuickMatOpen(false);
                              }}
                            >
                              {v.size.trim() || `#${vIdx + 1}`} ({v.recipes.length})
                            </Button>
                          ))}
                        </div>
                      )}

                      {(capacityInfo.maxServings !== null || estActiveCost !== null) && (
                        <Alert tone={capacityInfo.maxServings === 0 ? 'warn' : 'good'}>
                          <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                            {capacityInfo.maxServings !== null && (
                              <span>
                                {t('متاح حالياً لتحضير:', 'Can currently make:')}{' '}
                                <strong className="ids-num">{capacityInfo.maxServings}</strong>{' '}
                                {t('بيعة', 'servings')}
                                {capacityInfo.limitingName
                                  ? ` · ${t('المحدِّد:', 'Limit:')} ${capacityInfo.limitingName}`
                                  : ''}
                              </span>
                            )}
                            {estActiveCost !== null && (
                              <span>
                                {t('تكلفة المكونات:', 'Recipe cost:')}{' '}
                                <strong className="ids-num">{estActiveCost.toFixed(2)}</strong>
                              </span>
                            )}
                          </div>
                        </Alert>
                      )}

                      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                        {uniqueMaterials.length > 0 && (
                          <Button
                            size="compact"
                            variant="secondary"
                            icon="plus"
                            onClick={() => {
                              const firstMat = uniqueMaterials[0];
                              if (!firstMat) return;
                              updateActiveRecipes((prev) => [
                                ...prev,
                                {
                                  material_id: String(firstMat.material_id),
                                  quantity: '1',
                                  unit: firstMat.unit,
                                },
                              ]);
                            }}
                          >
                            {t('إضافة مكوّن خام', 'Add Ingredient')}
                          </Button>
                        )}
                        <Button
                          size="compact"
                          variant="ghost"
                          icon="plus"
                          onClick={() => {
                            setQuickMatTargetVariantIdx(activeRecipeTarget);
                            setQuickMatOpen(
                              (prev) => !prev || quickMatTargetVariantIdx !== activeRecipeTarget,
                            );
                          }}
                        >
                          {t('+ مادة خام جديدة', '+ New Raw Material')}
                        </Button>
                      </div>

                      {quickMatOpen && (
                        <div
                          style={{
                            display: 'grid',
                            gap: 8,
                            padding: 10,
                            borderRadius: 8,
                            border: '1px solid var(--ids-accent)',
                            background: 'var(--ids-raised)',
                          }}
                        >
                          <div className="ids-form-2">
                            <Input
                              label={t('اسم المادة الخام *', 'Material Name *')}
                              placeholder={t('مثال: حليب، بُن، سكر...', 'e.g. Milk, Coffee Beans')}
                              value={quickMatName}
                              onChange={(e) => setQuickMatName(e.target.value)}
                            />
                            <Select
                              label={t('وحدة التخزين', 'Unit')}
                              value={quickMatUnit}
                              onChange={(e) => setQuickMatUnit(e.target.value)}
                              options={MEASUREMENT_UNITS.map((u) => ({
                                value: u.code,
                                label: isAr ? u.label_ar : u.label_en,
                              }))}
                            />
                          </div>
                          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr auto', gap: 8, alignItems: 'end' }}>
                            <Input
                              label={t('الرصيد الابتدائي', 'Initial Stock')}
                              type="number"
                              step="any"
                              min="0"
                              value={quickMatQty}
                              onChange={(e) => setQuickMatQty(e.target.value)}
                              dir="ltr"
                            />
                            <Input
                              label={t('تكلفة الوحدة', 'Cost / Unit')}
                              type="number"
                              step="0.01"
                              min="0"
                              value={quickMatCost}
                              onChange={(e) => setQuickMatCost(e.target.value)}
                              dir="ltr"
                            />
                            <div style={{ display: 'flex', gap: 4 }}>
                              <Button size="compact" variant="primary" loading={savingQuickMat} onClick={() => void handleSaveQuickMaterial()}>
                                {t('حفظ وإضافة', 'Add')}
                              </Button>
                              <Button size="compact" variant="ghost" onClick={() => setQuickMatOpen(false)}>
                                {t('إغلاق', 'Close')}
                              </Button>
                            </div>
                          </div>
                        </div>
                      )}

                      {activeRecipes.length === 0 && !quickMatOpen && (
                        <div className="ids-muted" style={{ fontSize: 12 }}>
                          {uniqueMaterials.length === 0
                            ? t('لا توجد مواد خام بعد. اضغط "+ مادة خام جديدة" لإضافة أول مادة الآن.', 'No raw materials yet. Click "+ New Raw Material".')
                            : t('اضغط "إضافة مكوّن خام" لاختيار المواد المطلوبة لهذا الصنف.', 'Click "Add Ingredient" to pick raw materials.')}
                        </div>
                      )}

                      {activeRecipes.map((rec, rIdx) => {
                        const mat = uniqueMaterials.find((m) => String(m.material_id) === rec.material_id);
                        const recUnits = compatibleUnits(mat?.unit ?? rec.unit);
                        const rowCap = estimateRecipeRowServings(rec);
                        return (
                          <div
                            key={rIdx}
                            style={{
                              display: 'grid',
                              gap: 4,
                              padding: 8,
                              borderRadius: 8,
                              border: '1px solid var(--ids-border)',
                              background: 'var(--ids-raised)',
                            }}
                          >
                            <div style={{ display: 'grid', gridTemplateColumns: '1.4fr 0.7fr 0.9fr auto', gap: 6, alignItems: 'end' }}>
                              <Select
                                label={t('المادة الخام', 'Material')}
                                value={rec.material_id}
                                onChange={(e) => {
                                  const nextMat = uniqueMaterials.find((m) => String(m.material_id) === e.target.value);
                                  updateActiveRecipes((prev) =>
                                    prev.map((item, idx) =>
                                      idx === rIdx
                                        ? { ...item, material_id: e.target.value, unit: nextMat?.unit ?? item.unit }
                                        : item,
                                    ),
                                  );
                                }}
                                options={uniqueMaterials.map((m) => ({
                                  value: String(m.material_id),
                                  label: `${m.name} (${formatQty(m.quantity)} ${unitShortLabel(m.unit, isAr)})`,
                                }))}
                              />
                              <Input
                                label={t('الكمية', 'Qty')}
                                type="number"
                                step="any"
                                value={rec.quantity}
                                onChange={(e) =>
                                  updateActiveRecipes((prev) =>
                                    prev.map((item, idx) => (idx === rIdx ? { ...item, quantity: e.target.value } : item)),
                                  )
                                }
                                dir="ltr"
                              />
                              <Select
                                label={t('الوحدة', 'Unit')}
                                value={rec.unit}
                                onChange={(e) =>
                                  updateActiveRecipes((prev) =>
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
                                onClick={() => updateActiveRecipes((prev) => prev.filter((_, idx) => idx !== rIdx))}
                              >
                                {t('حذف', 'Del')}
                              </Button>
                            </div>
                            {mat && (
                              <div className="ids-muted" style={{ fontSize: 11.5 }}>
                                {t('الرصيد المتاح:', 'Available:')}{' '}
                                <strong className="ids-num">
                                  {formatQty(mat.quantity)} {unitShortLabel(mat.unit, isAr)}
                                </strong>
                                {rowCap !== null && (
                                  <>
                                    {' · '}
                                    {t('يكفي لـ', 'Enough for')}{' '}
                                    <strong className="ids-num">{rowCap}</strong>{' '}
                                    {t('بيعة', 'servings')}
                                  </>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              </div>
            </div>
          );
        })()}
      </Dialog>

      {/* Delete Category Confirm */}
      <Dialog
        open={Boolean(deleteCatTarget)}
        onClose={() => setDeleteCatTarget(null)}
        size="sm"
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
        size="sm"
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
