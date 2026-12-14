import { useEffect, useRef, type ReactNode } from 'react';

export type DialogSize = 'sm' | 'md' | 'lg' | 'xl';

export interface DialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  footer?: ReactNode;
  closeLabel?: string;
  className?: string;
  size?: DialogSize;
}

export function Dialog({
  open,
  onClose,
  title,
  children,
  footer,
  closeLabel = '✕',
  className,
  size = 'md',
}: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (open && !el.open) {
      el.showModal();
    } else if (!open && el.open) {
      el.close();
    }
  }, [open]);

  return (
    <dialog
      ref={ref}
      className={`ids-dialog ids-dialog--${size}${className ? ` ${className}` : ''}`}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <div className="ids-dialog-head">
        <h2>{title}</h2>
        <button
          type="button"
          className="ids-input-action"
          aria-label={closeLabel}
          onClick={onClose}
        >
          ✕
        </button>
      </div>
      <div className="ids-dialog-body">{children}</div>
      {footer && <div className="ids-dialog-foot">{footer}</div>}
    </dialog>
  );
}
