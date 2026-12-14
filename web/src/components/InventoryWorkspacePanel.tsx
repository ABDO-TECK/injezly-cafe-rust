import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Dialog,
  Input,
  Select,
  StatCard,
  Surface,
  Switch,
  useToast,
  type TableColumn,
} from './iids';
import {
  apiClient,
  ApiError,
  type InventoryAdjustMode,
  type InventoryHistoryEntry,
  type InventoryItem,
  type MaterialHistoryEntry,
  type MaterialStockItem,
  type OwnerBranch,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';
import { compatibleUnits, formatQty, MEASUREMENT_UNITS, unitShortLabel } from '../lib/units';

export interface InventoryWorkspacePanelProps {
  mode: 'owner' | 'manager';
  branchId: number | null;
  branches?: OwnerBranch[];
  inventoryEnabled?: boolean;
  allowNegativeStock?: boolean;
  currencySymbol?: string;
}

type InventorySubTab = 'products' | 'materials' | 'history';
type StockFilterMode = 'all' | 'low' | 'out';

function historyTone(type: string): 'good' | 'warn' | 'bad' | 'info' {
  switch (type) {
    case 'add':
    case 'transfer_in':
      return 'good';
    case 'order':
    case 'audit':
      return 'info';
    case 'waste':
      return 'warn';
    default:
      return 'bad';
  }
}

export function InventoryWorkspacePanel({
  mode,
  branchId,
  branches = [],
  inventoryEnabled = true,
  allowNegativeStock = false,
  currencySymbol = 'ج.م',
}: InventoryWorkspacePanelProps) {
  const { isAr, t } = useI18n();
  const { pushToast } = useToast();

  const [subTab, setSubTab] = useState<InventorySubTab>('products');
  const [loading, setLoading] = useState(true);
  const [inventory, setInventory] = useState<InventoryItem[]>([]);
  const [history, setHistory] = useState<InventoryHistoryEntry[]>([]);
  const [materials, setMaterials] = useState<MaterialStockItem[]>([]);
  const [materialHistory, setMaterialHistory] = useState<MaterialHistoryEntry[]>([]);

  const [search, setSearch] = useState('');
  const [stockFilter, setStockFilter] = useState<StockFilterMode>('all');
  const [historyKind, setHistoryKind] = useState<'products' | 'materials'>('products');

  // Product Adjust Dialog
  const [adjustTarget, setAdjustTarget] = useState<InventoryItem | null>(null);
  const [adjustMode, setAdjustMode] = useState<InventoryAdjustMode>('add');
  const [adjustAmount, setAdjustAmount] = useState('1');
  const [adjustNotes, setAdjustNotes] = useState('');
  const [savingAdjust, setSavingAdjust] = useState(false);

  // Product Inventory Meta Dialog (unit, min stock, cost)
  const [metaTarget, setMetaTarget] = useState<InventoryItem | null>(null);
  const [metaUnit, setMetaUnit] = useState('piece');
  const [metaMinStock, setMetaMinStock] = useState('5');
  const [metaCost, setMetaCost] = useState('');
  const [savingMeta, setSavingMeta] = useState(false);

  // Transfer Variant Dialog (Owner only)
  const [transferVarTarget, setTransferVarTarget] = useState<InventoryItem | null>(null);
  const [transferToBranch, setTransferToBranch] = useState('');
  const [transferAmount, setTransferAmount] = useState('1');
  const [transferNotes, setTransferNotes] = useState('');
  const [savingTransfer, setSavingTransfer] = useState(false);

  // Material CRUD Modal
  const [matModalOpen, setMatModalOpen] = useState(false);
  const [editingMaterial, setEditingMaterial] = useState<MaterialStockItem | null>(null);
  const [matName, setMatName] = useState('');
  const [matSku, setMatSku] = useState('');
  const [matCategory, setMatCategory] = useState('');
  const [matUnit, setMatUnit] = useState('kg');
  const [matCost, setMatCost] = useState('0');
  const [matMinStock, setMatMinStock] = useState('1');
  const [matInitQty, setMatInitQty] = useState('0');
  const [matBranchScope, setMatBranchScope] = useState<string>('');
  const [matActive, setMatActive] = useState(true);
  const [savingMat, setSavingMat] = useState(false);
  const [deleteMatTarget, setDeleteMatTarget] = useState<MaterialStockItem | null>(null);
  const [deletingMat, setDeletingMat] = useState(false);

  // Material Adjust Dialog
  const [adjustMatTarget, setAdjustMatTarget] = useState<MaterialStockItem | null>(null);
  const [adjustMatMode, setAdjustMatMode] = useState<InventoryAdjustMode>('add');
  const [adjustMatAmount, setAdjustMatAmount] = useState('1');
  const [adjustMatNotes, setAdjustMatNotes] = useState('');
  const [savingAdjustMat, setSavingAdjustMat] = useState(false);

  // Material Transfer Dialog (Owner only)
  const [transferMatTarget, setTransferMatTarget] = useState<MaterialStockItem | null>(null);
  const [transferMatToBranch, setTransferMatToBranch] = useState('');
  const [transferMatAmount, setTransferMatAmount] = useState('1');
  const [transferMatNotes, setTransferMatNotes] = useState('');
  const [savingMatTransfer, setSavingMatTransfer] = useState(false);

  // Bulk Link Material to Variants Dialog
  const [linkMatTarget, setLinkMatTarget] = useState<MaterialStockItem | null>(null);
  const [linkMode, setLinkMode] = useState<'link' | 'unlink'>('link');
  const [linkQty, setLinkQty] = useState('1');
  const [linkUnit, setLinkUnit] = useState('piece');
  const [linkSearch, setLinkSearch] = useState('');
  const [linkSelected, setLinkSelected] = useState<Set<number>>(new Set());
  const [linkBusy, setLinkBusy] = useState(false);

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      if (mode === 'owner') {
        const [inv, hist, mats, matHist] = await Promise.all([
          apiClient.getOwnerInventory(branchId),
          apiClient.getOwnerInventoryHistory(branchId, 80),
          apiClient.getOwnerMaterials(branchId),
          apiClient.getOwnerMaterialHistory(branchId, 80),
        ]);
        setInventory(inv);
        setHistory(hist);
        setMaterials(mats);
        setMaterialHistory(matHist);
      } else {
        const [inv, hist, mats, matHist] = await Promise.all([
          apiClient.getManagerInventory(branchId),
          apiClient.getManagerInventoryHistory(branchId, 80),
          apiClient.getManagerMaterials(branchId),
          apiClient.getManagerMaterialHistory(branchId, 80),
        ]);
        setInventory(inv);
        setHistory(hist);
        setMaterials(mats);
        setMaterialHistory(matHist);
      }
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تحميل بيانات المخزون', 'Failed to load inventory'),
        'bad',
      );
    } finally {
      setLoading(false);
    }
  }, [mode, branchId, pushToast, t]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  useRealtimeReload(
    (ev) =>
      ev.event === 'inventory_updated' ||
      ev.event === 'order_created' ||
      ev.event === 'order_paid' ||
      ev.event === 'order_cancelled' ||
      ev.event === 'catalog_updated' ||
      ev.event === 'availability_updated' ||
      ev.event === 'settings_updated',
    () => {
      void loadData();
    },
    220,
  );

  const stats = useMemo(() => {
    let low = 0;
    let out = 0;
    let totalValue = 0;
    for (const item of inventory) {
      if (item.track_inventory) {
        if (item.has_recipe) {
          const cap = item.available_servings ?? 0;
          if (cap <= 0) out += 1;
          else if (cap <= 5) low += 1;
        } else {
          if (item.quantity <= 0) out += 1;
          else if (item.quantity <= item.min_stock_level) low += 1;
        }
      }
      const unitCost = Number(item.cost_per_unit ?? 0);
      if (Number.isFinite(unitCost) && unitCost > 0 && item.quantity > 0 && !item.has_recipe) {
        totalValue += item.quantity * unitCost;
      }
    }
    let matAlerts = 0;
    for (const m of materials) {
      if (m.quantity <= m.min_stock_level) matAlerts += 1;
      const mc = Number(m.cost_per_unit ?? 0);
      if (Number.isFinite(mc) && mc > 0 && m.quantity > 0) {
        totalValue += m.quantity * mc;
      }
    }
    return {
      totalItems: inventory.length,
      low,
      out,
      matAlerts,
      totalMaterials: materials.length,
      totalValue,
    };
  }, [inventory, materials]);

  const filteredInventory = useMemo(() => {
    const q = search.trim().toLowerCase();
    return inventory.filter((item) => {
      if (stockFilter === 'low') {
        if (!item.track_inventory) return false;
        if (item.has_recipe) {
          const cap = item.available_servings ?? 0;
          if (!(cap > 0 && cap <= 5)) return false;
        } else if (!(item.quantity > 0 && item.quantity <= item.min_stock_level)) {
          return false;
        }
      }
      if (stockFilter === 'out') {
        if (!item.track_inventory) return false;
        const eff = item.has_recipe ? (item.available_servings ?? 0) : item.quantity;
        if (eff > 0) return false;
      }
      if (!q) return true;
      return (
        item.product_name.toLowerCase().includes(q) ||
        item.size.toLowerCase().includes(q) ||
        (item.category_name ?? '').toLowerCase().includes(q) ||
        item.branch_name.toLowerCase().includes(q)
      );
    });
  }, [inventory, search, stockFilter]);

  const filteredMaterials = useMemo(() => {
    const q = search.trim().toLowerCase();
    return materials.filter((m) => {
      if (stockFilter === 'low' && !(m.quantity > 0 && m.quantity <= m.min_stock_level)) {
        return false;
      }
      if (stockFilter === 'out' && m.quantity > 0) {
        return false;
      }
      if (!q) return true;
      return (
        m.name.toLowerCase().includes(q) ||
        (m.sku ?? '').toLowerCase().includes(q) ||
        (m.category ?? '').toLowerCase().includes(q) ||
        m.branch_name.toLowerCase().includes(q)
      );
    });
  }, [materials, search, stockFilter]);

  function openAdjustDialog(item: InventoryItem, presetMode: InventoryAdjustMode = 'add') {
    setAdjustTarget(item);
    setAdjustMode(presetMode);
    setAdjustAmount(presetMode === 'set' || presetMode === 'audit' ? String(item.quantity) : '1');
    setAdjustNotes('');
  }

  async function handleSaveAdjust() {
    if (!adjustTarget) return;
    const num = Number(adjustAmount);
    if (!Number.isFinite(num) || num < 0) {
      pushToast(t('يرجى إدخال كمية صالحة', 'Enter a valid quantity'), 'warn');
      return;
    }
    setSavingAdjust(true);
    try {
      if (mode === 'owner') {
        await apiClient.adjustOwnerInventory({
          branch_id: adjustTarget.branch_id,
          variant_id: adjustTarget.variant_id,
          mode: adjustMode,
          amount: adjustAmount,
          notes: adjustNotes.trim() || undefined,
        });
      } else {
        await apiClient.adjustManagerInventory({
          branch_id: adjustTarget.branch_id,
          variant_id: adjustTarget.variant_id,
          mode: adjustMode,
          amount: adjustAmount,
          notes: adjustNotes.trim() || undefined,
        });
      }
      pushToast(t('تم تحديث رصيد المخزون بنجاح', 'Inventory updated'), 'good');
      setAdjustTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل تعديل المخزون', 'Adjustment failed'), 'bad');
    } finally {
      setSavingAdjust(false);
    }
  }

  function openMetaDialog(item: InventoryItem) {
    setMetaTarget(item);
    setMetaUnit(item.unit || 'piece');
    setMetaMinStock(String(item.min_stock_level ?? 5));
    setMetaCost(item.cost_per_unit ?? '');
  }

  async function handleSaveMeta() {
    if (!metaTarget) return;
    setSavingMeta(true);
    try {
      const payload = {
        branch_id: metaTarget.branch_id,
        variant_id: metaTarget.variant_id,
        unit: metaUnit,
        min_stock_level: metaMinStock || '0',
        cost_per_unit: metaCost.trim() || null,
      };
      if (mode === 'owner') {
        await apiClient.updateOwnerInventoryMeta(payload);
      } else {
        await apiClient.updateManagerInventoryMeta(payload);
      }
      pushToast(t('تم تحديث بيانات الصنف بنجاح', 'Item settings updated'), 'good');
      setMetaTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل التحديث', 'Update failed'), 'bad');
    } finally {
      setSavingMeta(false);
    }
  }

  function openTransferVariant(item: InventoryItem) {
    setTransferVarTarget(item);
    const other = branches.find((b) => b.id !== item.branch_id);
    setTransferToBranch(other ? String(other.id) : '');
    setTransferAmount('1');
    setTransferNotes('');
  }

  async function handleConfirmTransferVariant() {
    if (!transferVarTarget || !transferToBranch) return;
    setSavingTransfer(true);
    try {
      await apiClient.transferOwnerInventory({
        from_branch_id: transferVarTarget.branch_id,
        to_branch_id: Number(transferToBranch),
        variant_id: transferVarTarget.variant_id,
        amount: transferAmount,
        notes: transferNotes.trim() || undefined,
      });
      pushToast(t('تم تحويل المخزون بين الفروع بنجاح', 'Stock transferred across branches'), 'good');
      setTransferVarTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل التحويل', 'Transfer failed'), 'bad');
    } finally {
      setSavingTransfer(false);
    }
  }

  function openCreateMaterial() {
    setEditingMaterial(null);
    setMatName('');
    setMatSku('');
    setMatCategory('');
    setMatUnit('kg');
    setMatCost('0');
    setMatMinStock('1');
    setMatInitQty('0');
    setMatBranchScope(branchId ? String(branchId) : '');
    setMatActive(true);
    setMatModalOpen(true);
  }

  function openEditMaterial(m: MaterialStockItem) {
    setEditingMaterial(m);
    setMatName(m.name);
    setMatSku(m.sku ?? '');
    setMatCategory(m.category ?? '');
    setMatUnit(m.unit || 'kg');
    setMatCost(m.cost_per_unit ?? '0');
    setMatMinStock(String(m.min_stock_level ?? 0));
    setMatInitQty(String(m.quantity ?? 0));
    setMatBranchScope(m.scope_branch_id ? String(m.scope_branch_id) : '');
    setMatActive(m.is_active);
    setMatModalOpen(true);
  }

  async function handleSaveMaterial() {
    const clean = matName.trim();
    if (!clean) {
      pushToast(t('اسم المادة الخام مطلوب', 'Material name is required'), 'warn');
      return;
    }
    setSavingMat(true);
    try {
      if (mode === 'owner') {
        const scope = matBranchScope ? Number(matBranchScope) : null;
        if (editingMaterial) {
          await apiClient.updateOwnerMaterial(editingMaterial.material_id, {
            branch_id: scope,
            name: clean,
            sku: matSku.trim() || undefined,
            category: matCategory.trim() || undefined,
            unit: matUnit,
            cost_per_unit: matCost || '0',
            min_stock_level: matMinStock || '0',
            is_active: matActive,
          });
        } else {
          await apiClient.createOwnerMaterial({
            branch_id: scope,
            name: clean,
            sku: matSku.trim() || undefined,
            category: matCategory.trim() || undefined,
            unit: matUnit,
            cost_per_unit: matCost || '0',
            min_stock_level: matMinStock || '0',
            initial_quantity: matInitQty || '0',
            is_active: matActive,
          });
        }
      } else {
        if (editingMaterial) {
          await apiClient.updateManagerMaterial(editingMaterial.material_id, {
            branch_id: branchId,
            name: clean,
            sku: matSku.trim() || undefined,
            category: matCategory.trim() || undefined,
            unit: matUnit,
            cost_per_unit: matCost || '0',
            min_stock_level: matMinStock || '0',
            is_active: matActive,
          });
        } else {
          await apiClient.createManagerMaterial({
            branch_id: branchId,
            name: clean,
            sku: matSku.trim() || undefined,
            category: matCategory.trim() || undefined,
            unit: matUnit,
            cost_per_unit: matCost || '0',
            min_stock_level: matMinStock || '0',
            initial_quantity: matInitQty || '0',
            is_active: matActive,
          });
        }
      }
      pushToast(
        editingMaterial
          ? t('تم تحديث المادة الخام بنجاح', 'Material updated')
          : t('تمت إضافة المادة الخام بنجاح', 'Material created'),
        'good',
      );
      setMatModalOpen(false);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ المادة الخام', 'Failed to save material'), 'bad');
    } finally {
      setSavingMat(false);
    }
  }

  async function handleConfirmDeleteMaterial() {
    if (!deleteMatTarget) return;
    setDeletingMat(true);
    try {
      if (mode === 'owner') {
        await apiClient.deleteOwnerMaterial(deleteMatTarget.material_id);
      } else {
        await apiClient.deleteManagerMaterial(deleteMatTarget.material_id, branchId);
      }
      pushToast(t('تم حذف المادة الخام بنجاح', 'Material deleted'), 'good');
      setDeleteMatTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حذف المادة الخام', 'Delete failed'), 'bad');
    } finally {
      setDeletingMat(false);
    }
  }

  async function handleSaveAdjustMaterial() {
    if (!adjustMatTarget) return;
    setSavingAdjustMat(true);
    try {
      const payload = {
        branch_id: adjustMatTarget.branch_id,
        material_id: adjustMatTarget.material_id,
        mode: adjustMatMode,
        amount: adjustMatAmount,
        notes: adjustMatNotes.trim() || undefined,
      };
      if (mode === 'owner') {
        await apiClient.adjustOwnerMaterial(payload);
      } else {
        await apiClient.adjustManagerMaterial(payload);
      }
      pushToast(t('تم تعديل رصيد المادة الخام بنجاح', 'Material stock updated'), 'good');
      setAdjustMatTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تعديل الرصيد', 'Adjustment failed'), 'bad');
    } finally {
      setSavingAdjustMat(false);
    }
  }

  async function handleConfirmTransferMaterial() {
    if (!transferMatTarget || !transferMatToBranch) return;
    setSavingMatTransfer(true);
    try {
      await apiClient.transferOwnerMaterial({
        from_branch_id: transferMatTarget.branch_id,
        to_branch_id: Number(transferMatToBranch),
        material_id: transferMatTarget.material_id,
        amount: transferMatAmount,
        notes: transferMatNotes.trim() || undefined,
      });
      pushToast(t('تم تحويل المادة الخام بين الفروع بنجاح', 'Material transferred'), 'good');
      setTransferMatTarget(null);
      await loadData();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('فشل التحويل', 'Transfer failed'), 'bad');
    } finally {
      setSavingMatTransfer(false);
    }
  }

  const linkCandidates = useMemo(() => {
    const byVariant = new Map<number, InventoryItem>();
    for (const row of inventory) {
      if (!byVariant.has(row.variant_id)) {
        byVariant.set(row.variant_id, row);
      }
    }
    return Array.from(byVariant.values()).sort((a, b) => {
      const catCmp = (a.category_name ?? '').localeCompare(b.category_name ?? '', 'ar');
      if (catCmp !== 0) return catCmp;
      const prodCmp = a.product_name.localeCompare(b.product_name, 'ar');
      if (prodCmp !== 0) return prodCmp;
      return a.size.localeCompare(b.size, 'ar');
    });
  }, [inventory]);

  const filteredLinkGroups = useMemo(() => {
    const q = linkSearch.trim().toLowerCase();
    const groups = new Map<string, InventoryItem[]>();
    for (const row of linkCandidates) {
      if (q) {
        const hay = `${row.product_name} ${row.size} ${row.category_name ?? ''}`.toLowerCase();
        if (!hay.includes(q)) continue;
      }
      const catLabel = row.category_name?.trim() || t('بدون فئة', 'Uncategorized');
      const list = groups.get(catLabel);
      if (list) {
        list.push(row);
      } else {
        groups.set(catLabel, [row]);
      }
    }
    return Array.from(groups.entries());
  }, [linkCandidates, linkSearch, t]);

  const linkCompatibleUnitOptions = useMemo(
    () =>
      compatibleUnits(linkMatTarget?.unit).map((u) => ({
        value: u.code,
        label: isAr ? u.label_ar : u.label_en,
      })),
    [linkMatTarget?.unit, isAr],
  );

  const linkConversionStats = useMemo(() => {
    let directToRecipe = 0;
    let revertToDirect = 0;
    if (!linkMatTarget) {
      return { directToRecipe, revertToDirect };
    }
    for (const row of linkCandidates) {
      if (!linkSelected.has(row.variant_id)) continue;
      if (row.track_inventory && !row.has_recipe) {
        directToRecipe += 1;
      }
      if (
        row.track_inventory &&
        row.recipe_components.length === 1 &&
        row.recipe_components[0].material_id === linkMatTarget.material_id
      ) {
        revertToDirect += 1;
      }
    }
    return { directToRecipe, revertToDirect };
  }, [linkCandidates, linkMatTarget, linkSelected]);

  function openLinkMaterialDialog(m: MaterialStockItem) {
    setLinkMatTarget(m);
    setLinkMode('link');
    setLinkQty('1');
    setLinkUnit(m.unit);
    setLinkSearch('');
    const preselected = new Set<number>();
    for (const row of linkCandidates) {
      if (row.recipe_components.some((c) => c.material_id === m.material_id)) {
        preselected.add(row.variant_id);
      }
    }
    setLinkSelected(preselected);
  }

  function toggleLinkVariant(variantId: number) {
    setLinkSelected((prev) => {
      const next = new Set(prev);
      if (next.has(variantId)) {
        next.delete(variantId);
      } else {
        next.add(variantId);
      }
      return next;
    });
  }

  function toggleLinkCategory(items: InventoryItem[]) {
    setLinkSelected((prev) => {
      const next = new Set(prev);
      const allSelected = items.every((item) => next.has(item.variant_id));
      for (const item of items) {
        if (allSelected) {
          next.delete(item.variant_id);
        } else {
          next.add(item.variant_id);
        }
      }
      return next;
    });
  }

  async function handleApplyLinkMaterial() {
    if (!linkMatTarget || linkSelected.size === 0) return;
    setLinkBusy(true);
    try {
      const variantIds = Array.from(linkSelected);
      const res =
        mode === 'owner'
          ? await apiClient.linkOwnerMaterialVariants(linkMatTarget.material_id, {
              variant_ids: variantIds,
              quantity_required: linkMode === 'link' ? linkQty : undefined,
              unit: linkMode === 'link' ? linkUnit : undefined,
              mode: linkMode,
            })
          : await apiClient.linkManagerMaterialVariants(linkMatTarget.material_id, {
              branch_id: branchId,
              variant_ids: variantIds,
              quantity_required: linkMode === 'link' ? linkQty : undefined,
              unit: linkMode === 'link' ? linkUnit : undefined,
              mode: linkMode,
            });

      const summary =
        res.mode === 'link'
          ? t(
              `تم ربط «${res.material_name}» بـ ${res.affected_variants} صنف${
                res.converted_from_direct > 0
                  ? ` (تم تحويل ${res.converted_from_direct} من رصيد مباشر إلى وصفة)`
                  : ''
              }`,
              `Linked ${res.material_name} to ${res.affected_variants} items`,
            )
          : t(
              `تم فك ربط «${res.material_name}» من ${res.affected_variants} صنف${
                res.reverted_to_direct > 0
                  ? ` (عاد ${res.reverted_to_direct} إلى رصيد مباشر)`
                  : ''
              }`,
              `Unlinked ${res.material_name} from ${res.affected_variants} items`,
            );
      pushToast(summary, 'good');
      setLinkMatTarget(null);
      await loadData();
    } catch (err) {
      pushToast(
        err instanceof ApiError ? err.message : t('تعذر تطبيق ربط المادة الخام', 'Bulk link failed'),
        'bad',
      );
    } finally {
      setLinkBusy(false);
    }
  }

  const unitOptions = useMemo(
    () =>
      MEASUREMENT_UNITS.map((u) => ({
        value: u.code,
        label: isAr ? u.label_ar : u.label_en,
      })),
    [isAr],
  );

  const inventoryColumns: TableColumn<InventoryItem>[] = [
    {
      key: 'prod',
      header: t('المنتج والحجم', 'Product & Size'),
      render: (r) => (
        <div>
          <strong>{r.product_name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {r.size}
            {r.category_name ? ` · ${r.category_name}` : ''}
            {r.shared_product_stock ? ` · ${t('مخزون موحد', 'Shared')}` : ''}
          </div>
        </div>
      ),
    },
    ...(mode === 'owner' && branchId === null
      ? [{ key: 'br', header: t('الفرع', 'Branch'), render: (r: InventoryItem) => r.branch_name }]
      : []),
    {
      key: 'qty',
      header: t('الرصيد الحالي', 'On Hand'),
      numeric: true,
      render: (r) => {
        if (!r.track_inventory) {
          return <Badge tone="neutral">{t('بدون تتبع', 'Untracked')}</Badge>;
        }
        if (r.has_recipe) {
          return <Badge tone="info">{t('حسب الوصفة', 'Recipe-Based')}</Badge>;
        }
        return (
          <Badge tone={r.quantity <= 0 ? 'bad' : r.quantity <= r.min_stock_level ? 'warn' : 'good'}>
            <span className="ids-num">
              {formatQty(r.quantity)} {unitShortLabel(r.unit, isAr)}
            </span>
          </Badge>
        );
      },
    },
    {
      key: 'capacity',
      header: t('يكفي لـ (القدرة البيعية)', 'Can Make'),
      render: (r) => {
        if (!r.track_inventory || r.available_servings === null || r.available_servings === undefined) {
          return <span className="ids-muted">{t('غير محدود', 'Unlimited')}</span>;
        }
        const cap = r.available_servings;
        const unitLabel = r.sell_by_weight ? unitShortLabel(r.unit, isAr) : t('بيعة', 'servings');
        return (
          <div style={{ display: 'grid', gap: 3 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Badge tone={cap <= 0 ? 'bad' : cap <= 5 ? 'warn' : 'good'}>
                <span className="ids-num">
                  {formatQty(cap)} {unitLabel}
                </span>
              </Badge>
              {r.limiting_material_name && (
                <span className="ids-muted" style={{ fontSize: 11.5 }}>
                  {t('المحدِّد:', 'Limit:')} <strong>{r.limiting_material_name}</strong>
                </span>
              )}
            </div>
            {r.has_recipe && r.recipe_components && r.recipe_components.length > 0 && (
              <div className="ids-muted" style={{ fontSize: 11 }}>
                {r.recipe_components
                  .map(
                    (c) =>
                      `${c.material_name}: ${formatQty(c.max_servings)} (${formatQty(c.required_qty)} ${unitShortLabel(c.required_unit, isAr)})`,
                  )
                  .join(' · ')}
              </div>
            )}
            {!r.has_recipe && !r.sell_by_weight && r.stock_deduction_qty > 0 && (
              <div className="ids-muted" style={{ fontSize: 11 }}>
                {t('يخصم', 'Deducts')}{' '}
                <span className="ids-num">
                  {formatQty(r.stock_deduction_qty)} {unitShortLabel(r.stock_deduction_unit, isAr)}
                </span>{' '}
                {t('لكل بيعة', '/ sale')}
              </div>
            )}
          </div>
        );
      },
    },
    {
      key: 'min',
      header: t('الحد الأدنى', 'Min Level'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {formatQty(r.min_stock_level)} {unitShortLabel(r.unit, isAr)}
        </span>
      ),
    },
    {
      key: 'cost',
      header: t('تكلفة الوحدة', 'Unit Cost'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {r.cost_per_unit ? `${r.cost_per_unit} ${currencySymbol}` : '—'}
        </span>
      ),
    },
    {
      key: 'act',
      header: t('إجراءات', 'Actions'),
      render: (r) => (
        <div className="mgr-row-actions">
          {r.has_recipe ? (
            <Button size="compact" variant="secondary" onClick={() => setSubTab('materials')}>
              {t('إدارة المواد الخام', 'Raw Materials')}
            </Button>
          ) : (
            <>
              <Button size="compact" variant="primary" onClick={() => openAdjustDialog(r, 'add')}>
                {t('تعديل رصيد', 'Adjust')}
              </Button>
              <Button size="compact" variant="secondary" onClick={() => openMetaDialog(r)}>
                {t('الوحدة/الحد', 'Meta')}
              </Button>
              {mode === 'owner' && branches.length > 1 && (
                <Button size="compact" variant="ghost" onClick={() => openTransferVariant(r)}>
                  {t('تحويل فرع', 'Transfer')}
                </Button>
              )}
            </>
          )}
        </div>
      ),
    },
  ];

  const materialColumns: TableColumn<MaterialStockItem>[] = [
    {
      key: 'name',
      header: t('المادة الخام', 'Raw Material'),
      render: (r) => (
        <div>
          <strong>{r.name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {r.category ? `${r.category} · ` : ''}
            {r.sku ? `SKU: ${r.sku} · ` : ''}
            <span className="ids-num">{r.linked_variants_count}</span> {t('وصفات مرتبطة', 'recipes')}
          </div>
        </div>
      ),
    },
    ...(mode === 'owner' && branchId === null
      ? [{ key: 'br', header: t('الفرع', 'Branch'), render: (r: MaterialStockItem) => r.branch_name }]
      : []),
    {
      key: 'qty',
      header: t('الرصيد', 'Stock'),
      numeric: true,
      render: (r) => (
        <Badge tone={r.quantity <= 0 ? 'bad' : r.quantity <= r.min_stock_level ? 'warn' : 'good'}>
          <span className="ids-num">
            {formatQty(r.quantity)} {unitShortLabel(r.unit, isAr)}
          </span>
        </Badge>
      ),
    },
    {
      key: 'min',
      header: t('الحد الأدنى', 'Min'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {formatQty(r.min_stock_level)} {unitShortLabel(r.unit, isAr)}
        </span>
      ),
    },
    {
      key: 'cost',
      header: t('التكلفة / وحدة', 'Unit Cost'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {r.cost_per_unit} {currencySymbol}
        </span>
      ),
    },
    {
      key: 'act',
      header: t('إجراءات', 'Actions'),
      render: (r) => (
        <div className="mgr-row-actions">
          <Button
            size="compact"
            variant="primary"
            onClick={() => {
              setAdjustMatTarget(r);
              setAdjustMatMode('add');
              setAdjustMatAmount('1');
              setAdjustMatNotes('');
            }}
          >
            {t('حركة رصيد', 'Adjust')}
          </Button>
          <Button size="compact" variant="secondary" onClick={() => openEditMaterial(r)}>
            {t('تعديل', 'Edit')}
          </Button>
          <Button size="compact" variant="secondary" onClick={() => openLinkMaterialDialog(r)}>
            {t('ربط بعدة أصناف', 'Link Items')}
          </Button>
          {mode === 'owner' && branches.length > 1 && (
            <Button
              size="compact"
              variant="ghost"
              onClick={() => {
                setTransferMatTarget(r);
                const other = branches.find((b) => b.id !== r.branch_id);
                setTransferMatToBranch(other ? String(other.id) : '');
                setTransferMatAmount('1');
                setTransferMatNotes('');
              }}
            >
              {t('تحويل فرع', 'Transfer')}
            </Button>
          )}
          <Button size="compact" variant="danger" icon="trash" onClick={() => setDeleteMatTarget(r)}>
            {t('حذف', 'Del')}
          </Button>
        </div>
      ),
    },
  ];

  const historyCols: TableColumn<InventoryHistoryEntry>[] = [
    {
      key: 'item',
      header: t('الصنف', 'Product'),
      render: (r) => (
        <div>
          <strong>{r.product_name}</strong>
          <div className="ids-muted" style={{ fontSize: 12 }}>
            {r.size} {mode === 'owner' && branchId === null ? `· ${r.branch_name}` : ''}
          </div>
        </div>
      ),
    },
    {
      key: 'type',
      header: t('النوع', 'Type'),
      render: (r) => <Badge tone={historyTone(r.type)}>{r.type}</Badge>,
    },
    {
      key: 'delta',
      header: t('التغيير', 'Delta'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {r.change_amount > 0 ? `+${formatQty(r.change_amount)}` : formatQty(r.change_amount)}{' '}
          {unitShortLabel(r.unit, isAr)}
        </span>
      ),
    },
    {
      key: 'after',
      header: t('من -> إلى', 'Before -> After'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {formatQty(r.old_quantity)} → {formatQty(r.new_quantity)}
        </span>
      ),
    },
    {
      key: 'notes',
      header: t('الملاحظات / المنفذ', 'Notes & User'),
      render: (r) => (
        <div>
          <div>{r.notes ?? '—'}</div>
          <div className="ids-muted" style={{ fontSize: 11 }}>
            {r.user_name} · {new Date(r.created_at).toLocaleString()}
          </div>
        </div>
      ),
    },
  ];

  const materialHistoryCols: TableColumn<MaterialHistoryEntry>[] = [
    {
      key: 'mat',
      header: t('المادة الخام', 'Material'),
      render: (r) => (
        <div>
          <strong>{r.material_name}</strong>
          {mode === 'owner' && branchId === null && (
            <div className="ids-muted" style={{ fontSize: 12 }}>
              {r.branch_name}
            </div>
          )}
        </div>
      ),
    },
    {
      key: 'type',
      header: t('النوع', 'Type'),
      render: (r) => <Badge tone={historyTone(r.type)}>{r.type}</Badge>,
    },
    {
      key: 'delta',
      header: t('التغيير', 'Delta'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {r.change_amount > 0 ? `+${formatQty(r.change_amount)}` : formatQty(r.change_amount)}{' '}
          {unitShortLabel(r.unit, isAr)}
        </span>
      ),
    },
    {
      key: 'after',
      header: t('من -> إلى', 'Before -> After'),
      numeric: true,
      render: (r) => (
        <span className="ids-num">
          {formatQty(r.old_quantity)} → {formatQty(r.new_quantity)}
        </span>
      ),
    },
    {
      key: 'notes',
      header: t('الملاحظات / المنفذ', 'Notes & User'),
      render: (r) => (
        <div>
          <div>{r.notes ?? '—'}</div>
          <div className="ids-muted" style={{ fontSize: 11 }}>
            {r.user_name} · {new Date(r.created_at).toLocaleString()}
          </div>
        </div>
      ),
    },
  ];

  const adjustModeOptions: Array<{ value: InventoryAdjustMode; label: string }> = [
    { value: 'add', label: t('إضافة / توريد (+)', 'Add / Restock (+)') },
    { value: 'remove', label: t('خصم يدوي (-)', 'Remove (-)') },
    { value: 'set', label: t('تعيين رصيد (=)', 'Set Exact (=)') },
    { value: 'waste', label: t('هالك / تالف', 'Waste / Spoilage') },
    { value: 'audit', label: t('جرد فعلي', 'Stock Audit') },
  ];

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      {!inventoryEnabled && (
        <Alert tone="warn">
          {t(
            'نظام المخزون معطل حالياً من الإعدادات: لن يتم خصم الكميات أو منع البيع عند الكاشير، لكن يمكنك متابعة الأرصدة أو إعادة تفعيل المخزون في أي وقت.',
            'Inventory tracking is currently disabled in settings: POS sales will not deduct or block stock.',
          )}
        </Alert>
      )}
      {inventoryEnabled && allowNegativeStock && (
        <Alert tone="info">
          {t(
            'البيع بالسالب مفعّل: سيسمح النظام بالبيع حتى لو وصل رصيد المخزون إلى صفر أو أقل.',
            'Negative stock sales are allowed in settings.',
          )}
        </Alert>
      )}

      <div className="ids-stat-grid">
        <StatCard
          label={t('أصناف المخزون', 'Product SKUs')}
          value={<span className="ids-num">{stats.totalItems}</span>}
          hint={t(`${stats.out} نافذ · ${stats.low} منخفض`, `${stats.out} out · ${stats.low} low`)}
          icon="layers"
          tone={stats.out > 0 ? 'bad' : stats.low > 0 ? 'warn' : 'good'}
        />
        <StatCard
          label={t('تنبيهات الحد الأدنى', 'Low Stock Alerts')}
          value={<span className="ids-num">{stats.low + stats.out}</span>}
          hint={t('أصناف تحت الحد المحدد', 'Items at or below min threshold')}
          icon="shield"
          tone={stats.low + stats.out > 0 ? 'warn' : 'good'}
        />
        <StatCard
          label={t('المواد الخام والمكونات', 'Raw Materials')}
          value={<span className="ids-num">{stats.totalMaterials}</span>}
          hint={t(`${stats.matAlerts} تنبيه نقص`, `${stats.matAlerts} low alerts`)}
          icon="coffee"
          tone={stats.matAlerts > 0 ? 'warn' : 'accent'}
        />
        <StatCard
          label={t('تقييم المخزون بالتكلفة', 'Stock Value (Cost)')}
          value={
            <span className="ids-num">
              {stats.totalValue.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}{' '}
              {currencySymbol}
            </span>
          }
          hint={t('بناءً على تكلفة الوحدة المسجلة', 'Calculated from unit cost')}
          icon="cash"
          tone="info"
        />
      </div>

      {/* Sub-navigation */}
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, alignItems: 'center', justifyContent: 'space-between' }}>
        <div className="mgr-filter-chips">
          <Button
            size="compact"
            variant={subTab === 'products' ? 'primary' : 'secondary'}
            onClick={() => setSubTab('products')}
          >
            {t('مخزون المنتجات', 'Products Stock')} ({inventory.length})
          </Button>
          <Button
            size="compact"
            variant={subTab === 'materials' ? 'primary' : 'secondary'}
            onClick={() => setSubTab('materials')}
          >
            {t('المواد الخام والوصفات', 'Raw Materials & Recipes')} ({materials.length})
          </Button>
          <Button
            size="compact"
            variant={subTab === 'history' ? 'primary' : 'secondary'}
            onClick={() => setSubTab('history')}
          >
            {t('سجل الحركات والتحويلات', 'Movement & Transfer Log')}
          </Button>
        </div>

        <div style={{ display: 'flex', gap: 8 }}>
          {subTab === 'materials' && (
            <Button size="compact" variant="primary" icon="plus" onClick={openCreateMaterial}>
              {t('إضافة مادة خام', 'Add Raw Material')}
            </Button>
          )}
          <Button size="compact" variant="secondary" icon="refresh" loading={loading} onClick={() => void loadData()}>
            {t('تحديث', 'Refresh')}
          </Button>
        </div>
      </div>

      {subTab !== 'history' && (
        <Surface noPadding>
          <div style={{ padding: '14px 16px', borderBottom: '1px solid var(--ids-border)' }}>
            <div className="mgr-filter-row" style={{ marginBottom: 0 }}>
              <div style={{ minWidth: 260, flex: '1 1 280px', maxWidth: 420 }}>
                <Input
                  label={t('بحث في المخزون', 'Search Inventory')}
                  placeholder={t('الاسم، الفئة، الفرع، SKU...', 'Name, category, branch, SKU...')}
                  leadingIcon="search"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </div>
              <div className="mgr-filter-chips">
                <Button
                  size="compact"
                  variant={stockFilter === 'all' ? 'primary' : 'secondary'}
                  onClick={() => setStockFilter('all')}
                >
                  {t('الكل', 'All')}
                </Button>
                <Button
                  size="compact"
                  variant={stockFilter === 'low' ? 'primary' : 'secondary'}
                  onClick={() => setStockFilter('low')}
                >
                  {t('قارب على النفاد', 'Low Stock')}
                </Button>
                <Button
                  size="compact"
                  variant={stockFilter === 'out' ? 'primary' : 'secondary'}
                  onClick={() => setStockFilter('out')}
                >
                  {t('نافذ / سالب', 'Out / Negative')}
                </Button>
              </div>
            </div>
          </div>

          {subTab === 'products' ? (
            <DataTable
              columns={inventoryColumns}
              rows={filteredInventory}
              rowKey={(r) => `${r.branch_id}-${r.variant_id}`}
              loading={loading}
              emptyTitle={t('لا توجد أصناف مخزون مطابقة', 'No matching inventory rows')}
            />
          ) : (
            <>
              <div style={{ padding: '12px 16px', borderBottom: '1px solid var(--ids-border)' }}>
                <Alert tone="info">
                  {t(
                    'المستلزمات المشتركة بين أكثر من صنف (مثل الأكواب الورقية والأغطية والعلب) تُسجَّل هنا مرة واحدة كمادة خام برصيد واحد، ثم تُربط بكل الأصناف التي تستهلكها عبر زر «ربط بعدة أصناف». لا تُدخل رصيدها داخل كل صنف على حدة. لا تتبّع الأكواب والأطباق القابلة لإعادة الاستخدام.',
                    'Shared consumables (paper cups, lids, boxes) should be created once here as a single raw material and linked to all matching products via "Link Items". Do not enter their stock inside each product separately, and do not track reusable ceramic/glassware.',
                  )}
                </Alert>
              </div>
              <DataTable
                columns={materialColumns}
                rows={filteredMaterials}
                rowKey={(r) => `${r.branch_id}-${r.material_id}`}
                loading={loading}
                emptyTitle={t('لا توجد مواد خام مسجلة بعد', 'No raw materials yet')}
              />
            </>
          )}
        </Surface>
      )}

      {subTab === 'history' && (
        <Surface
          title={t('سجل حركات المخزون', 'Stock Audit & Movement Log')}
          action={
            <div className="mgr-filter-chips">
              <Button
                size="compact"
                variant={historyKind === 'products' ? 'primary' : 'secondary'}
                onClick={() => setHistoryKind('products')}
              >
                {t('حركات المنتجات', 'Product Movements')}
              </Button>
              <Button
                size="compact"
                variant={historyKind === 'materials' ? 'primary' : 'secondary'}
                onClick={() => setHistoryKind('materials')}
              >
                {t('حركات المواد الخام', 'Material Movements')}
              </Button>
            </div>
          }
          noPadding
        >
          {historyKind === 'products' ? (
            <DataTable
              columns={historyCols}
              rows={history}
              rowKey={(r) => String(r.id)}
              loading={loading}
              emptyTitle={t('لا توجد حركات مسجلة', 'No product movements')}
            />
          ) : (
            <DataTable
              columns={materialHistoryCols}
              rows={materialHistory}
              rowKey={(r) => String(r.id)}
              loading={loading}
              emptyTitle={t('لا توجد حركات مواد خام مسجلة', 'No material movements')}
            />
          )}
        </Surface>
      )}

      {/* Product Adjust Dialog */}
      <Dialog
        open={Boolean(adjustTarget)}
        onClose={() => setAdjustTarget(null)}
        title={
          adjustTarget
            ? t(
                `حركة مخزون: ${adjustTarget.product_name} (${adjustTarget.size})`,
                `Adjust Stock: ${adjustTarget.product_name} (${adjustTarget.size})`,
              )
            : ''
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setAdjustTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingAdjust} onClick={() => void handleSaveAdjust()}>
              {t('تأكيد الحركة', 'Apply Adjustment')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          {adjustTarget && (
            <Alert tone="info">
              {t(
                `الرصيد الحالي في ${adjustTarget.branch_name}: ${formatQty(adjustTarget.quantity)} ${unitShortLabel(adjustTarget.unit, isAr)}`,
                `Current stock at ${adjustTarget.branch_name}: ${formatQty(adjustTarget.quantity)} ${unitShortLabel(adjustTarget.unit, isAr)}`,
              )}
            </Alert>
          )}
          <Select
            label={t('نوع الحركة', 'Operation Mode')}
            value={adjustMode}
            onChange={(e) => setAdjustMode(e.target.value as InventoryAdjustMode)}
            options={adjustModeOptions}
          />
          <Input
            label={
              adjustMode === 'set' || adjustMode === 'audit'
                ? t(`الرصيد الجديد (${unitShortLabel(adjustTarget?.unit, isAr)})`, 'New Quantity')
                : t(`الكمية (${unitShortLabel(adjustTarget?.unit, isAr)})`, 'Quantity')
            }
            type="number"
            step="any"
            min="0"
            value={adjustAmount}
            onChange={(e) => setAdjustAmount(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('السبب / الملاحظة (اختياري)', 'Reason / Notes (Optional)')}
            value={adjustNotes}
            onChange={(e) => setAdjustNotes(e.target.value)}
          />
        </div>
      </Dialog>

      {/* Product Inventory Meta Dialog */}
      <Dialog
        open={Boolean(metaTarget)}
        onClose={() => setMetaTarget(null)}
        title={
          metaTarget
            ? t(
                `إعدادات المخزون: ${metaTarget.product_name} (${metaTarget.size})`,
                `Inventory Meta: ${metaTarget.product_name}`,
              )
            : ''
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setMetaTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingMeta} onClick={() => void handleSaveMeta()}>
              {t('حفظ', 'Save')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          <Select
            label={t('وحدة القياس', 'Measurement Unit')}
            value={metaUnit}
            onChange={(e) => setMetaUnit(e.target.value)}
            options={unitOptions}
          />
          <Input
            label={t('تنبيه الحد الأدنى للطلب', 'Minimum Stock Alert Threshold')}
            type="number"
            step="any"
            min="0"
            value={metaMinStock}
            onChange={(e) => setMetaMinStock(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('تكلفة الوحدة (اختياري)', 'Unit Cost (Optional)')}
            type="number"
            step="0.01"
            min="0"
            value={metaCost}
            onChange={(e) => setMetaCost(e.target.value)}
            dir="ltr"
          />
        </div>
      </Dialog>

      {/* Transfer Variant Dialog (Owner) */}
      <Dialog
        open={Boolean(transferVarTarget)}
        onClose={() => setTransferVarTarget(null)}
        title={
          transferVarTarget
            ? t(
                `تحويل مخزون: ${transferVarTarget.product_name} (${transferVarTarget.size})`,
                `Transfer Stock: ${transferVarTarget.product_name}`,
              )
            : ''
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setTransferVarTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant="primary"
              loading={savingTransfer}
              onClick={() => void handleConfirmTransferVariant()}
            >
              {t('تنفيذ التحويل', 'Transfer Stock')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          {transferVarTarget && (
            <Alert tone="info">
              {t(
                `الفرع المصدر: ${transferVarTarget.branch_name} (${formatQty(transferVarTarget.quantity)} ${unitShortLabel(transferVarTarget.unit, isAr)})`,
                `From ${transferVarTarget.branch_name}`,
              )}
            </Alert>
          )}
          <Select
            label={t('الفرع المستلم', 'Destination Branch')}
            value={transferToBranch}
            onChange={(e) => setTransferToBranch(e.target.value)}
            options={branches
              .filter((b) => b.id !== transferVarTarget?.branch_id)
              .map((b) => ({ value: String(b.id), label: b.name }))}
          />
          <Input
            label={t(`الكمية المحولة (${unitShortLabel(transferVarTarget?.unit, isAr)})`, 'Quantity to Transfer')}
            type="number"
            step="any"
            min="0.001"
            value={transferAmount}
            onChange={(e) => setTransferAmount(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('ملاحظات التحويل (اختياري)', 'Transfer Notes')}
            value={transferNotes}
            onChange={(e) => setTransferNotes(e.target.value)}
          />
        </div>
      </Dialog>

      {/* Raw Material Create/Edit Dialog */}
      <Dialog
        open={matModalOpen}
        onClose={() => setMatModalOpen(false)}
        size="lg"
        title={
          editingMaterial ? t('تعديل مادة خام', 'Edit Raw Material') : t('إضافة مادة خام جديدة', 'Add Raw Material')
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setMatModalOpen(false)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingMat} onClick={() => void handleSaveMaterial()}>
              {t('حفظ', 'Save')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          <Input
            label={t('اسم المادة الخام *', 'Material Name *')}
            placeholder={t('مثال: حبوب بن إسبريسو، حليب طازج، سكر، أكواب ورقية...', 'e.g. Espresso Beans, Milk...')}
            value={matName}
            onChange={(e) => setMatName(e.target.value)}
          />
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <Select
              label={t('وحدة القياس', 'Unit')}
              value={matUnit}
              onChange={(e) => setMatUnit(e.target.value)}
              options={unitOptions}
            />
            <Input
              label={t('التكلفة لكل وحدة', 'Cost Per Unit')}
              type="number"
              step="0.01"
              min="0"
              value={matCost}
              onChange={(e) => setMatCost(e.target.value)}
              dir="ltr"
            />
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <Input
              label={t('الحد الأدنى للتنبيه', 'Min Alert Stock')}
              type="number"
              step="any"
              min="0"
              value={matMinStock}
              onChange={(e) => setMatMinStock(e.target.value)}
              dir="ltr"
            />
            {!editingMaterial && (
              <Input
                label={t('الرصيد الافتتاحي', 'Initial Stock')}
                type="number"
                step="any"
                min="0"
                value={matInitQty}
                onChange={(e) => setMatInitQty(e.target.value)}
                dir="ltr"
              />
            )}
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <Input
              label={t('الفئة (اختياري)', 'Category (Optional)')}
              value={matCategory}
              onChange={(e) => setMatCategory(e.target.value)}
            />
            <Input
              label={t('الكود / SKU (اختياري)', 'SKU (Optional)')}
              value={matSku}
              onChange={(e) => setMatSku(e.target.value)}
              dir="ltr"
            />
          </div>
          {mode === 'owner' && !editingMaterial && branches.length > 0 && (
            <Select
              label={t('الفرع', 'Branch Scope')}
              value={matBranchScope}
              onChange={(e) => setMatBranchScope(e.target.value)}
              options={[
                { value: '', label: t('كل الفروع', 'All Branches') },
                ...branches.map((b) => ({ value: String(b.id), label: b.name })),
              ]}
            />
          )}
          <Switch checked={matActive} onChange={setMatActive} label={t('المادة مفعلة', 'Active')} />
        </div>
      </Dialog>

      {/* Adjust Material Dialog */}
      <Dialog
        open={Boolean(adjustMatTarget)}
        onClose={() => setAdjustMatTarget(null)}
        title={adjustMatTarget ? t(`تعديل رصيد: ${adjustMatTarget.name}`, `Adjust: ${adjustMatTarget.name}`) : ''}
        footer={
          <>
            <Button variant="secondary" onClick={() => setAdjustMatTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingAdjustMat} onClick={() => void handleSaveAdjustMaterial()}>
              {t('تطبيق', 'Apply')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          {adjustMatTarget && (
            <Alert tone="info">
              {t(
                `الرصيد الحالي: ${formatQty(adjustMatTarget.quantity)} ${unitShortLabel(adjustMatTarget.unit, isAr)}`,
                `Current: ${formatQty(adjustMatTarget.quantity)} ${unitShortLabel(adjustMatTarget.unit, isAr)}`,
              )}
            </Alert>
          )}
          <Select
            label={t('نوع الحركة', 'Operation Mode')}
            value={adjustMatMode}
            onChange={(e) => setAdjustMatMode(e.target.value as InventoryAdjustMode)}
            options={adjustModeOptions}
          />
          <Input
            label={t(`الكمية (${unitShortLabel(adjustMatTarget?.unit, isAr)})`, 'Amount')}
            type="number"
            step="any"
            min="0"
            value={adjustMatAmount}
            onChange={(e) => setAdjustMatAmount(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('ملاحظات (اختياري)', 'Notes (Optional)')}
            value={adjustMatNotes}
            onChange={(e) => setAdjustMatNotes(e.target.value)}
          />
        </div>
      </Dialog>

      {/* Transfer Material Dialog (Owner) */}
      <Dialog
        open={Boolean(transferMatTarget)}
        onClose={() => setTransferMatTarget(null)}
        title={transferMatTarget ? t(`تحويل مادة خام: ${transferMatTarget.name}`, `Transfer: ${transferMatTarget.name}`) : ''}
        footer={
          <>
            <Button variant="secondary" onClick={() => setTransferMatTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="primary" loading={savingMatTransfer} onClick={() => void handleConfirmTransferMaterial()}>
              {t('تحويل', 'Transfer')}
            </Button>
          </>
        }
      >
        <div className="mgr-form-grid">
          <Select
            label={t('الفرع المستلم', 'Destination Branch')}
            value={transferMatToBranch}
            onChange={(e) => setTransferMatToBranch(e.target.value)}
            options={branches
              .filter((b) => b.id !== transferMatTarget?.branch_id)
              .map((b) => ({ value: String(b.id), label: b.name }))}
          />
          <Input
            label={t(`الكمية (${unitShortLabel(transferMatTarget?.unit, isAr)})`, 'Quantity')}
            type="number"
            step="any"
            min="0.001"
            value={transferMatAmount}
            onChange={(e) => setTransferMatAmount(e.target.value)}
            dir="ltr"
          />
          <Input
            label={t('ملاحظات (اختياري)', 'Notes')}
            value={transferMatNotes}
            onChange={(e) => setTransferMatNotes(e.target.value)}
          />
        </div>
      </Dialog>

      {/* Bulk Link Material to Variants Dialog */}
      <Dialog
        open={Boolean(linkMatTarget)}
        onClose={() => setLinkMatTarget(null)}
        size="lg"
        title={
          linkMatTarget
            ? t(`ربط «${linkMatTarget.name}» بعدة أصناف`, `Link "${linkMatTarget.name}" to Products`)
            : ''
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setLinkMatTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button
              variant={linkMode === 'unlink' ? 'danger' : 'primary'}
              loading={linkBusy}
              disabled={linkSelected.size === 0}
              onClick={() => void handleApplyLinkMaterial()}
            >
              {t('تطبيق', 'Apply')} ({linkSelected.size})
            </Button>
          </>
        }
      >
        {linkMatTarget && (
          <div style={{ display: 'grid', gap: 12 }}>
            <div className="ids-tabs">
              <Button
                size="compact"
                variant={linkMode === 'link' ? 'primary' : 'secondary'}
                onClick={() => setLinkMode('link')}
              >
                {t('ربط/تحديث الكمية', 'Link / Update Qty')}
              </Button>
              <Button
                size="compact"
                variant={linkMode === 'unlink' ? 'primary' : 'secondary'}
                onClick={() => setLinkMode('unlink')}
              >
                {t('إلغاء الربط', 'Unlink')}
              </Button>
            </div>

            {linkMode === 'link' && (
              <div className="ids-form-2">
                <Input
                  label={t('الكمية المخصومة لكل بيعة', 'Deducted Quantity per Sale')}
                  type="number"
                  step="0.001"
                  min="0.001"
                  value={linkQty}
                  onChange={(e) => setLinkQty(e.target.value)}
                  dir="ltr"
                />
                <Select
                  label={t('وحدة الخصم', 'Deduction Unit')}
                  value={linkUnit}
                  onChange={(e) => setLinkUnit(e.target.value)}
                  options={linkCompatibleUnitOptions}
                />
              </div>
            )}

            <Input
              label={t('بحث عن صنف أو فئة', 'Filter Products or Category')}
              placeholder={t('اسم الصنف، الحجم، أو الفئة...', 'Product, size, or category...')}
              leadingIcon="search"
              value={linkSearch}
              onChange={(e) => setLinkSearch(e.target.value)}
            />

            {linkMode === 'link' && linkConversionStats.directToRecipe > 0 && (
              <Alert tone="warn">
                {t(
                  `سيتحوّل ${linkConversionStats.directToRecipe} صنف من «رصيد مباشر» إلى الخصم من المواد الخام، ولن يُستخدم رصيدها المباشر الحالي بعد الآن.`,
                  `${linkConversionStats.directToRecipe} item(s) will switch from Direct Stock to raw-material recipes, and their previous direct stock counter will no longer be deducted.`,
                )}
              </Alert>
            )}

            {linkMode === 'unlink' && linkConversionStats.revertToDirect > 0 && (
              <Alert tone="warn">
                {t(
                  `${linkConversionStats.revertToDirect} صنف سيعود إلى «رصيد مباشر»`,
                  `${linkConversionStats.revertToDirect} item(s) will revert to Direct Stock`,
                )}
              </Alert>
            )}

            <div
              style={{
                maxHeight: 360,
                overflowY: 'auto',
                border: '1px solid var(--ids-border)',
                borderRadius: 10,
                padding: 10,
                display: 'grid',
                gap: 12,
              }}
            >
              {filteredLinkGroups.length === 0 ? (
                <div className="ids-muted" style={{ padding: 12, textAlign: 'center' }}>
                  {t('لا توجد أصناف مطابقة للبحث', 'No matching products found')}
                </div>
              ) : (
                filteredLinkGroups.map(([catLabel, items]) => {
                  const allCatSelected =
                    items.length > 0 && items.every((item) => linkSelected.has(item.variant_id));
                  return (
                    <div
                      key={catLabel}
                      style={{
                        display: 'grid',
                        gap: 6,
                        paddingBottom: 10,
                        borderBottom: '1px solid var(--ids-border)',
                      }}
                    >
                      <div
                        style={{
                          display: 'flex',
                          justifyContent: 'space-between',
                          alignItems: 'center',
                          gap: 8,
                        }}
                      >
                        <strong style={{ fontSize: 13 }}>{catLabel}</strong>
                        <label
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            gap: 6,
                            fontSize: 12.5,
                            cursor: 'pointer',
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={allCatSelected}
                            onChange={() => toggleLinkCategory(items)}
                          />
                          <span>{t('تحديد الكل', 'Select All')}</span>
                        </label>
                      </div>

                      <div style={{ display: 'grid', gap: 6 }}>
                        {items.map((r) => {
                          const linkedComp = r.recipe_components.find(
                            (c) => c.material_id === linkMatTarget.material_id,
                          );
                          return (
                            <label
                              key={r.variant_id}
                              style={{
                                display: 'flex',
                                justifyContent: 'space-between',
                                alignItems: 'center',
                                gap: 10,
                                padding: '6px 8px',
                                borderRadius: 8,
                                background: linkSelected.has(r.variant_id)
                                  ? 'var(--ids-raised)'
                                  : 'transparent',
                                cursor: 'pointer',
                              }}
                            >
                              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                                <input
                                  type="checkbox"
                                  checked={linkSelected.has(r.variant_id)}
                                  onChange={() => toggleLinkVariant(r.variant_id)}
                                />
                                <span>
                                  {r.product_name} — {r.size}
                                </span>
                              </span>
                              {linkedComp ? (
                                <Badge tone="info">
                                  {t('مرتبط', 'Linked')} ({formatQty(linkedComp.required_qty)}{' '}
                                  {unitShortLabel(linkedComp.required_unit, isAr)})
                                </Badge>
                              ) : r.has_recipe ? (
                                <Badge tone="neutral">{t('وصفة', 'Recipe')}</Badge>
                              ) : !r.track_inventory ? (
                                <Badge tone="neutral">{t('بدون تتبع', 'No Tracking')}</Badge>
                              ) : (
                                <Badge tone="warn">{t('رصيد مباشر', 'Direct Stock')}</Badge>
                              )}
                            </label>
                          );
                        })}
                      </div>
                    </div>
                  );
                })
              )}
            </div>
          </div>
        )}
      </Dialog>

      {/* Delete Material Confirm */}
      <Dialog
        open={Boolean(deleteMatTarget)}
        onClose={() => setDeleteMatTarget(null)}
        size="sm"
        title={t('حذف مادة خام', 'Delete Material')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setDeleteMatTarget(null)}>
              {t('إلغاء', 'Cancel')}
            </Button>
            <Button variant="danger" loading={deletingMat} onClick={() => void handleConfirmDeleteMaterial()}>
              {t('تأكيد الحذف', 'Confirm')}
            </Button>
          </>
        }
      >
        {deleteMatTarget && (
          <Alert tone="bad">
            {t(`هل تريد حذف المادة الخام "${deleteMatTarget.name}"؟`, `Delete "${deleteMatTarget.name}"?`)}
          </Alert>
        )}
      </Dialog>
    </div>
  );
}
