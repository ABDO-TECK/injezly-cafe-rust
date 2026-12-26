import { Component, type ErrorInfo, type ReactNode } from 'react';
import { reportClientErrorSilently } from '../lib/diagnostics';

function isArabicLocale(): boolean {
  try {
    return window.localStorage.getItem('injezly_lang') !== 'en';
  } catch {
    return true;
  }
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
  details: string;
  copied: boolean;
}

export class ErrorBoundary extends Component<{ children: ReactNode }, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    hasError: false,
    message: '',
    details: '',
    copied: false,
  };

  static getDerivedStateFromError(error: Error): Partial<ErrorBoundaryState> {
    const isAr = isArabicLocale();
    return {
      hasError: true,
      message:
        error?.message ||
        (isAr
          ? 'حدث خطأ غير متوقع أثناء عرض الصفحة'
          : 'An unexpected error occurred while rendering this page'),
      details: error?.stack || String(error),
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    const details = [error.stack ?? error.message, info.componentStack ?? '']
      .filter(Boolean)
      .join('\n\n');
    this.setState({ details });
    void reportClientErrorSilently({
      error_code: 'react_error_boundary',
      module: 'ui_render',
      title: isArabicLocale() ? 'توقف مفاجئ في عرض الشاشة' : 'Unexpected Screen Crash',
      message: error.message || 'UI render error',
      technical_details: details,
    });
  }

  private handleCopy = async () => {
    const isAr = isArabicLocale();
    const header = isAr ? 'خطأ في إنجزلي كافيه:' : 'Injezly Cafe Error:';
    const text = `${header}\n${this.state.message}\n\n${this.state.details}`;
    try {
      await navigator.clipboard.writeText(text);
      this.setState({ copied: true });
    } catch {
      // ignore clipboard failures
    }
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const isAr = isArabicLocale();

    return (
      <div
        dir={isAr ? 'rtl' : 'ltr'}
        style={{
          minHeight: '100vh',
          display: 'grid',
          placeItems: 'center',
          padding: 24,
          background: 'var(--ids-canvas)',
          color: 'var(--ids-text)',
        }}
      >
        <div
          style={{
            maxWidth: 540,
            width: '100%',
            padding: 24,
            borderRadius: 16,
            border: '1px solid var(--ids-border)',
            background: 'var(--ids-surface)',
            display: 'grid',
            gap: 14,
          }}
        >
          <h2 style={{ margin: 0, fontSize: 20 }}>
            {isAr ? 'حدث خطأ غير متوقع في النظام' : 'An unexpected error occurred'}
          </h2>
          <p style={{ margin: 0, opacity: 0.8, fontSize: 14, lineHeight: 1.6 }}>
            {isAr
              ? 'تم تسجيل تفاصيل العطل تلقائياً لإرساله للدعم الفني. يمكنك نسخ التفاصيل أو إعادة تحميل الصفحة للمتابعة.'
              : 'Crash details have been logged automatically for technical support. You can copy details or reload the page to continue.'}
          </p>
          <div
            dir="ltr"
            style={{
              padding: 12,
              borderRadius: 10,
              background: 'var(--ids-danger-bg)',
              border: '1px solid var(--ids-danger-border)',
              color: 'var(--ids-danger)',
              fontSize: 12,
              fontFamily: 'monospace',
              maxHeight: 160,
              overflow: 'auto',
              whiteSpace: 'pre-wrap',
            }}
          >
            {this.state.message}
          </div>
          <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
            <button
              type="button"
              onClick={() => window.location.reload()}
              style={{
                padding: '10px 16px',
                borderRadius: 10,
                border: 0,
                background: 'var(--ids-accent)',
                color: 'var(--ids-on-accent)',
                fontWeight: 700,
                cursor: 'pointer',
              }}
            >
              {isAr ? 'إعادة تحميل النظام' : 'Reload Application'}
            </button>
            <button
              type="button"
              onClick={() => void this.handleCopy()}
              style={{
                padding: '10px 16px',
                borderRadius: 10,
                border: '1px solid var(--ids-border-strong)',
                background: 'transparent',
                color: 'inherit',
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              {this.state.copied
                ? isAr
                  ? 'تم نسخ التفاصيل'
                  : 'Details Copied'
                : isAr
                  ? 'نسخ تفاصيل العطل'
                  : 'Copy Error Details'}
            </button>
          </div>
        </div>
      </div>
    );
  }
}
