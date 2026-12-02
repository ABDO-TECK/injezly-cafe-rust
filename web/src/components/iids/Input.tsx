import { useId, type InputHTMLAttributes, type ReactNode } from 'react';
import { Icon, type IconName } from './Icon';

export interface InputProps extends Omit<InputHTMLAttributes<HTMLInputElement>, 'size'> {
  label: string;
  hint?: string;
  error?: string | null;
  leadingIcon?: IconName;
  trailingAction?: ReactNode;
  mono?: boolean;
}

export function Input({
  label,
  hint,
  error,
  leadingIcon,
  trailingAction,
  mono = false,
  disabled,
  className,
  id,
  ...rest
}: InputProps) {
  const generatedId = useId();
  const inputId = id ?? generatedId;
  const errorId = `${inputId}-error`;
  const hintId = `${inputId}-hint`;

  const wrapClasses = [
    'ids-input-wrap',
    error ? 'is-invalid' : '',
    disabled ? 'is-disabled' : '',
  ]
    .filter(Boolean)
    .join(' ');

  const inputClasses = ['ids-input', mono ? 'ids-mono' : '', className ?? '']
    .filter(Boolean)
    .join(' ');

  const describedBy = [error ? errorId : '', hint ? hintId : ''].filter(Boolean).join(' ') || undefined;

  return (
    <div className="ids-field">
      <label className="ids-label" htmlFor={inputId}>
        <span>{label}</span>
      </label>

      <div className={wrapClasses}>
        {leadingIcon && (
          <span className="ids-input-icon" aria-hidden="true">
            <Icon name={leadingIcon} size={16} />
          </span>
        )}
        <input
          id={inputId}
          className={inputClasses}
          disabled={disabled}
          aria-invalid={Boolean(error) || undefined}
          aria-describedby={describedBy}
          {...rest}
        />
        {trailingAction}
      </div>

      {error && (
        <div id={errorId} className="ids-field-error" role="alert">
          <Icon name="alert" size={14} />
          <span>{error}</span>
        </div>
      )}
      {hint && !error && (
        <div id={hintId} className="ids-field-hint">
          {hint}
        </div>
      )}
    </div>
  );
}
