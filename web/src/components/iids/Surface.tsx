import type { ReactNode } from 'react';

export interface SurfaceProps {
  title?: string;
  subtitle?: string;
  action?: ReactNode;
  children: ReactNode;
  noPadding?: boolean;
}

export function Surface({ title, subtitle, action, children, noPadding = false }: SurfaceProps) {
  return (
    <section className="ids-surface">
      {(title || subtitle || action) && (
        <header className="ids-surface-head">
          <div>
            {title && <h2>{title}</h2>}
            {subtitle && <p>{subtitle}</p>}
          </div>
          {action && <div>{action}</div>}
        </header>
      )}
      <div className={noPadding ? undefined : 'ids-surface-body'}>{children}</div>
    </section>
  );
}
