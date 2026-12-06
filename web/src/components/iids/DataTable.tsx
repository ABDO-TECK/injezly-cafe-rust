import type { ReactNode } from 'react';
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
}: DataTableProps<T>) {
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
          {rows.map((row) => (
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
    </div>
  );
}
