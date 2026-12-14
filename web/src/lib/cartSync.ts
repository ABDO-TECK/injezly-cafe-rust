import type { ModifierGroup, PosProduct } from './api';

export interface SelectedCartModifier {
  id: number;
  name: string;
  price: number;
}

export interface SyncableCartLine {
  productId: number;
  variantId: number | null;
  productName: string;
  variantSize: string | null;
  unitPrice: number;
  baseUnitPrice?: number;
  modifiers?: SelectedCartModifier[];
  stockQty?: number | null;
  requiresBarista?: boolean;
}

export interface CartSyncResult<T extends SyncableCartLine> {
  nextLines: T[];
  changed: boolean;
  priceChangedCount: number;
  removedCount: number;
}

/**
 * Reconciles active POS/Waiter cart items against the latest catalog
 * so live product price, modifier price, size, stock, or availability changes
 * take effect immediately before submitting an order or collecting payment.
 */
export function reconcileCartWithCatalog<T extends SyncableCartLine>(
  lines: T[],
  products: PosProduct[],
  modifierGroups: ModifierGroup[] = [],
): CartSyncResult<T> {
  if (lines.length === 0 || products.length === 0) {
    return {
      nextLines: lines,
      changed: false,
      priceChangedCount: 0,
      removedCount: 0,
    };
  }

  let changed = false;
  let priceChangedCount = 0;
  let removedCount = 0;
  const nextLines: T[] = [];

  const optById = new Map<number, { name: string; price: number }>();
  for (const grp of modifierGroups) {
    for (const opt of grp.options) {
      optById.set(opt.id, { name: opt.name, price: Number(opt.price) || 0 });
    }
  }

  for (const line of lines) {
    const prod = products.find((p) => p.id === line.productId);
    if (!prod) {
      changed = true;
      removedCount += 1;
      continue;
    }

    let nextMods = line.modifiers;
    let modSum = (line.modifiers ?? []).reduce((acc, m) => acc + (Number(m.price) || 0), 0);
    if (line.modifiers && line.modifiers.length > 0 && modifierGroups.length > 0) {
      const updatedMods: SelectedCartModifier[] = [];
      for (const m of line.modifiers) {
        const fresh = optById.get(m.id);
        if (fresh) {
          updatedMods.push({ id: m.id, name: fresh.name, price: fresh.price });
        }
      }
      if (
        updatedMods.length !== line.modifiers.length ||
        updatedMods.some(
          (m, idx) =>
            m.name !== line.modifiers![idx].name ||
            Math.abs(m.price - line.modifiers![idx].price) > 0.001,
        )
      ) {
        changed = true;
        nextMods = updatedMods;
      }
      modSum = updatedMods.reduce((acc, m) => acc + m.price, 0);
    }

    if (line.variantId != null) {
      const variant = prod.variants.find((v) => v.id === line.variantId);
      if (!variant || !variant.is_available) {
        changed = true;
        removedCount += 1;
        continue;
      }

      const nextBase = Number(variant.price) || 0;
      const nextPrice = Number((nextBase + modSum).toFixed(2));
      const nextSize = variant.size;
      const nextName = prod.name;
      const nextStock = variant.available_servings ?? variant.stock_qty;
      const nextReqBarista = prod.requires_barista ?? true;

      const priceChanged = Math.abs(nextPrice - line.unitPrice) > 0.001;
      const metaChanged =
        nextName !== line.productName ||
        nextSize !== line.variantSize ||
        (line.baseUnitPrice !== undefined && Math.abs(nextBase - line.baseUnitPrice) > 0.001) ||
        (line.stockQty !== undefined && nextStock !== line.stockQty) ||
        (line.requiresBarista !== undefined && nextReqBarista !== line.requiresBarista);

      if (priceChanged || metaChanged || nextMods !== line.modifiers) {
        changed = true;
        if (priceChanged) priceChangedCount += 1;
        nextLines.push({
          ...line,
          productName: nextName,
          variantSize: nextSize,
          unitPrice: nextPrice,
          ...(line.baseUnitPrice !== undefined ? { baseUnitPrice: nextBase } : {}),
          ...(nextMods !== undefined ? { modifiers: nextMods } : {}),
          ...(line.stockQty !== undefined ? { stockQty: nextStock } : {}),
          ...(line.requiresBarista !== undefined ? { requiresBarista: nextReqBarista } : {}),
        });
      } else {
        nextLines.push(line);
      }
    } else {
      const nextBase = Number(prod.base_price) || 0;
      const nextPrice = Number((nextBase + modSum).toFixed(2));
      const nextName = prod.name;
      const nextReqBarista = prod.requires_barista ?? true;
      const priceChanged = Math.abs(nextPrice - line.unitPrice) > 0.001;
      const metaChanged =
        nextName !== line.productName ||
        (line.baseUnitPrice !== undefined && Math.abs(nextBase - line.baseUnitPrice) > 0.001) ||
        (line.requiresBarista !== undefined && nextReqBarista !== line.requiresBarista);

      if (priceChanged || metaChanged || nextMods !== line.modifiers) {
        changed = true;
        if (priceChanged) priceChangedCount += 1;
        nextLines.push({
          ...line,
          productName: nextName,
          unitPrice: nextPrice,
          ...(line.baseUnitPrice !== undefined ? { baseUnitPrice: nextBase } : {}),
          ...(nextMods !== undefined ? { modifiers: nextMods } : {}),
          ...(line.requiresBarista !== undefined ? { requiresBarista: nextReqBarista } : {}),
        });
      } else {
        nextLines.push(line);
      }
    }
  }

  return { nextLines, changed, priceChangedCount, removedCount };
}
