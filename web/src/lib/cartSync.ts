import type { PosProduct } from './api';

export interface SyncableCartLine {
  productId: number;
  variantId: number | null;
  productName: string;
  variantSize: string | null;
  unitPrice: number;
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
 * Reconciles active POS/Waiter cart items against the latest WebSocket catalog
 * so live product price, name, size, stock, or availability changes take effect
 * immediately before submitting an order or collecting payment.
 */
export function reconcileCartWithCatalog<T extends SyncableCartLine>(
  lines: T[],
  products: PosProduct[],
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

  for (const line of lines) {
    const prod = products.find((p) => p.id === line.productId);
    if (!prod) {
      changed = true;
      removedCount += 1;
      continue;
    }

    if (line.variantId != null) {
      const variant = prod.variants.find((v) => v.id === line.variantId);
      if (!variant || !variant.is_available) {
        changed = true;
        removedCount += 1;
        continue;
      }

      const nextPrice = Number(variant.price) || 0;
      const nextSize = variant.size;
      const nextName = prod.name;
      const nextStock = variant.available_servings ?? variant.stock_qty;
      const nextReqBarista = prod.requires_barista ?? true;

      const priceChanged = Math.abs(nextPrice - line.unitPrice) > 0.001;
      const metaChanged =
        nextName !== line.productName ||
        nextSize !== line.variantSize ||
        (line.stockQty !== undefined && nextStock !== line.stockQty) ||
        (line.requiresBarista !== undefined && nextReqBarista !== line.requiresBarista);

      if (priceChanged || metaChanged) {
        changed = true;
        if (priceChanged) priceChangedCount += 1;
        nextLines.push({
          ...line,
          productName: nextName,
          variantSize: nextSize,
          unitPrice: nextPrice,
          ...(line.stockQty !== undefined ? { stockQty: nextStock } : {}),
          ...(line.requiresBarista !== undefined ? { requiresBarista: nextReqBarista } : {}),
        });
      } else {
        nextLines.push(line);
      }
    } else {
      const nextPrice = Number(prod.base_price) || 0;
      const nextName = prod.name;
      const nextReqBarista = prod.requires_barista ?? true;
      const priceChanged = Math.abs(nextPrice - line.unitPrice) > 0.001;
      const metaChanged =
        nextName !== line.productName ||
        (line.requiresBarista !== undefined && nextReqBarista !== line.requiresBarista);

      if (priceChanged || metaChanged) {
        changed = true;
        if (priceChanged) priceChangedCount += 1;
        nextLines.push({
          ...line,
          productName: nextName,
          unitPrice: nextPrice,
          ...(line.requiresBarista !== undefined ? { requiresBarista: nextReqBarista } : {}),
        });
      } else {
        nextLines.push(line);
      }
    }
  }

  return { nextLines, changed, priceChangedCount, removedCount };
}
