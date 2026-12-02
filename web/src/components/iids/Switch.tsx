import { useId } from 'react';

export interface SwitchProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
}

export function Switch({ checked, onChange, label, disabled = false }: SwitchProps) {
  const id = useId();
  return (
    <div className="ids-switch-row">
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        className="ids-switch"
        onClick={() => onChange(!checked)}
      >
        <span className="ids-switch-thumb" aria-hidden="true" />
      </button>
      <label htmlFor={id} style={{ cursor: disabled ? 'not-allowed' : 'pointer' }}>
        {label}
      </label>
    </div>
  );
}
