import { useEffect, useState, type ReactNode } from 'react';
import { Button } from './Button';
import { Icon } from './Icon';

export interface TableColumn<T> {
  key: string;
  header: string;
  numeric?: boolean;
  render: (row: T) => ReactNode;
}

export interface DataTableProps<T> {
  columns: TableColumn<T>[];
  rows: T[];
  rowKey: (row: T) => string;
  loading?: boolean;
  error?: string | null;
  onRetry?: () => void;
  retryLabel?: string;
  emptyTitle?: string;
  emptyActionLabel?: string;
  onEmptyReset?: () => void;
  pageSize?: number;
  pageSizeOptions?: number[];
  disablePagination?: boolean;
}

export function DataTable<T>({
  columns,
  rows,
  rowKey,
  loading = false,
  error = null,
  onRetry,
  retryLabel = 'Retry',
  emptyTitle = 'No results',
  emptyActionLabel,
  onEmptyReset,
  pageSize = 10,
  pageSizeOptions = [10, 25, 50],
  disablePagination = false,
}: DataTableProps<T>) {
  const [page, setPage] = useState(1);
  const [currentPageSize, setCurrentPageSize] = useState(pageSize);

  useEffect(() => {
    setCurrentPageSize(pageSize);
  }, [pageSize]);

  const totalPages = Math.max(1, Math.ceil(rows.length / Math.max(1, currentPageSize)));
  const safePage = Math.min(page, totalPages);

  useEffect(() => {
    if (page > totalPages) {
      setPage(totalPages);
    }
  }, [page, totalPages]);

  if (loading) {
    return (
      <div className="ids-surface-body" style={{ display: 'grid', gap: 10 }} aria-busy="true">
        <div className="ids-skeleton-row" style={{ width: '92%' }} />
        <div className="ids-skeleton-row" style={{ width: '100%' }} />
        <div className="ids-skeleton-row" style={{ width: '84%' }} />
      </div>
    );
  }

  if (error) {
    return (
      <div className="ids-table-state" role="alert">
        <Icon name="alert" size={26} style={{ color: 'var(--ids-danger)' }} />
        <div style={{ color: 'var(--ids-danger)' }}>{error}</div>
        {onRetry && (
          <Button variant="secondary" size="compact" icon="refresh" onClick={onRetry}>
            {retryLabel}
          </Button>
        )}
      </div>
    );
  }

  if (rows.length === 0) {
    return (
      <div className="ids-table-state">
        <Icon name="search" size={24} />
        <div>{emptyTitle}</div>
        {onEmptyReset && emptyActionLabel && (
          <Button variant="secondary" size="compact" onClick={onEmptyReset}>
            {emptyActionLabel}
          </Button>
        )}
      </div>
    );
  }

  const startIndex = disablePagination ? 0 : (safePage - 1) * currentPageSize;
  const endIndex = disablePagination ? rows.length : Math.min(rows.length, startIndex + currentPageSize);
  const visibleRows = disablePagination ? rows : rows.slice(startIndex, endIndex);
  const minOption = Math.min(...pageSizeOptions, currentPageSize);
  const showPagination = !disablePagination && rows.length > minOption;
  const isRtl =
    typeof document !== 'undefined' &&
    (document.documentElement.dir === 'rtl' || document.documentElement.lang === 'ar');

  const pageWindowStart = Math.max(1, Math.min(safePage - 2, Math.max(1, totalPages - 4)));
  const pageNumbers: number[] = [];
  for (let p = pageWindowStart; p <= Math.min(totalPages, pageWindowStart + 4); p++) {
    pageNumbers.push(p);
  }

  return (
    <div className="ids-table-wrap">
      <table className="ids-table">
        <thead>
          <tr>
            {columns.map((col) => (
              <th key={col.key} className={col.numeric ? 'ids-table-num-col' : undefined}>
                {col.header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {visibleRows.map((row) => (
            <tr key={rowKey(row)}>
              {columns.map((col) => (
                <td key={col.key} className={col.numeric ? 'ids-table-num-col' : undefined}>
                  {col.numeric ? <span className="ids-num">{col.render(row)}</span> : col.render(row)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>

      {showPagination && (
        <div className="ids-pagination">
          <div className="ids-pagination-info">
            <span className="ids-num">
              {isRtl
                ? `عرض ${startIndex + 1}–${endIndex} من ${rows.length}`
                : `Showing ${startIndex + 1}–${endIndex} of ${rows.length}`}
            </span>
            <label className="ids-pagination-size">
              <span>{isRtl ? 'لكل صفحة:' : 'Per page:'}</span>
              <select
                className="ids-input ids-pagination-select"
                value={currentPageSize}
                onChange={(e) => {
                  setCurrentPageSize(Number(e.target.value));
                  setPage(1);
                }}
              >
                {pageSizeOptions.map((opt) => (
                  <option key={opt} value={opt}>
                    {opt}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="ids-pagination-pages">
            <Button
              variant="secondary"
              size="compact"
              disabled={safePage <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
            >
              {isRtl ? 'السابق' : 'Prev'}
            </Button>
            {pageNumbers.map((num) => (
              <button
                key={num}
                type="button"
                className={`ids-page-btn ids-num ${num === safePage ? 'is-active' : ''}`}
                onClick={() => setPage(num)}
              >
                {num}
              </button>
            ))}
            <Button
              variant="secondary"
              size="compact"
              disabled={safePage >= totalPages}
              onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
            >
              {isRtl ? 'التالي' : 'Next'}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
