import { useMemo } from 'react';
import { Button } from './Button';

export interface PaginationProps {
  totalItems: number;
  page: number;
  pageSize: number;
  onPageChange: (nextPage: number) => void;
  onPageSizeChange?: (nextSize: number) => void;
  pageSizeOptions?: number[];
  compact?: boolean;
  alwaysShow?: boolean;
  className?: string;
}

export function Pagination({
  totalItems,
  page,
  pageSize,
  onPageChange,
  onPageSizeChange,
  pageSizeOptions = [12, 24, 36, 48],
  compact = false,
  alwaysShow = false,
  className = '',
}: PaginationProps) {
  const safeSize = Math.max(1, pageSize);
  const totalPages = Math.max(1, Math.ceil(totalItems / safeSize));
  const safePage = Math.min(Math.max(1, page), totalPages);
  const minOption = Math.min(...pageSizeOptions, safeSize);

  const pageNumbers = useMemo(() => {
    const winStart = Math.max(1, Math.min(safePage - 2, Math.max(1, totalPages - 4)));
    const winEnd = Math.min(totalPages, winStart + 4);
    const nums: number[] = [];
    for (let p = winStart; p <= winEnd; p++) nums.push(p);
    return nums;
  }, [safePage, totalPages]);

  if (!alwaysShow && (totalItems === 0 || (totalItems <= minOption && totalPages <= 1))) {
    return null;
  }

  const startIndex = totalItems === 0 ? 0 : (safePage - 1) * safeSize + 1;
  const endIndex = Math.min(totalItems, safePage * safeSize);
  const isRtl =
    typeof document !== 'undefined' &&
    (document.documentElement.dir === 'rtl' || document.documentElement.lang.startsWith('ar'));

  return (
    <nav
      className={`ids-pagination ids-pagination--card${compact ? ' is-compact' : ''}${className ? ` ${className}` : ''}`}
      aria-label={isRtl ? 'التنقل بين الصفحات' : 'Pagination'}
    >
      <div className="ids-pagination-info">
        <span className="ids-num">
          {isRtl
            ? `عرض ${startIndex}–${endIndex} من ${totalItems}`
            : `Showing ${startIndex}–${endIndex} of ${totalItems}`}
        </span>
        {onPageSizeChange && pageSizeOptions.length > 1 && (
          <label className="ids-pagination-size">
            <span>{isRtl ? 'لكل صفحة:' : 'Per page:'}</span>
            <select
              className="ids-input ids-pagination-select"
              value={safeSize}
              onChange={(e) => {
                onPageSizeChange(Number(e.target.value));
                onPageChange(1);
              }}
            >
              {pageSizeOptions.map((opt) => (
                <option key={opt} value={opt}>
                  {opt}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      <div className="ids-pagination-pages">
        <Button
          variant="secondary"
          size="compact"
          disabled={safePage <= 1}
          onClick={() => onPageChange(Math.max(1, safePage - 1))}
        >
          {isRtl ? 'السابق' : 'Prev'}
        </Button>
        {pageNumbers.map((num) => (
          <button
            key={num}
            type="button"
            className={`ids-page-btn ids-num${num === safePage ? ' is-active' : ''}`}
            aria-current={num === safePage ? 'page' : undefined}
            onClick={() => onPageChange(num)}
          >
            {num}
          </button>
        ))}
        <Button
          variant="secondary"
          size="compact"
          disabled={safePage >= totalPages}
          onClick={() => onPageChange(Math.min(totalPages, safePage + 1))}
        >
          {isRtl ? 'التالي' : 'Next'}
        </Button>
      </div>
    </nav>
  );
}
