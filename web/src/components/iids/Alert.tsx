import type { ReactNode } from 'react';
import { Icon, type IconName } from './Icon';

export type AlertTone = 'info' | 'good' | 'warn' | 'bad';

const ALERT_ICON: Record<AlertTone, IconName> = {
  info: 'shield',
  good: 'check',
  warn: 'alert',
  bad: 'alert',
};

export interface AlertProps {
  tone?: AlertTone;
  title?: string;
  children: ReactNode;
  action?: ReactNode;
}

export function Alert({ tone = 'info', title, children, action }: AlertProps) {
  return (
    <div className={`ids-alert ids-alert-${tone}`} role={tone === 'bad' ? 'alert' : 'status'}>
      <div className="ids-alert-main">
        <Icon name={ALERT_ICON[tone]} size={18} style={{ marginTop: 1 }} />
        <div>
          {title && <div className="ids-alert-title">{title}</div>}
          <div>{children}</div>
        </div>
      </div>
      {action && <div>{action}</div>}
    </div>
  );
}
