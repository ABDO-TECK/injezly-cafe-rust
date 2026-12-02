import type { ReactNode } from 'react';
import { Icon, type IconName } from './Icon';

export type StatTone = 'default' | 'good' | 'warn' | 'bad' | 'info' | 'accent';

const TONE_COLOR: Record<StatTone, string | undefined> = {
  default: undefined,
  good: 'var(--ids-success)',
  warn: 'var(--ids-warning)',
  bad: 'var(--ids-danger)',
  info: 'var(--ids-info)',
  accent: 'var(--ids-accent)',
};

export interface StatCardProps {
  label: string;
  value: ReactNode;
  hint?: string;
  icon?: IconName;
  tone?: StatTone;
}

export function StatCard({ label, value, hint, icon, tone = 'default' }: StatCardProps) {
  return (
    <article className="ids-stat">
      <div className="ids-stat-top">
        <span>{label}</span>
        {icon && <Icon name={icon} size={16} />}
      </div>
      <div className="ids-stat-value" style={TONE_COLOR[tone] ? { color: TONE_COLOR[tone] } : undefined}>
        {value}
      </div>
      {hint && <div className="ids-stat-foot">{hint}</div>}
    </article>
  );
}
