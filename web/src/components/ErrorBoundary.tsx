import { Component, type ErrorInfo, type ReactNode } from 'react';
import { reportClientErrorSilently } from '../lib/diagnostics';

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
    return {
      hasError: true,
      message: error?.message || 'حدث خطأ غير متوقع أثناء عرض الصفحة',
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
      title: 'توقف مفاجئ في عرض الشاشة',
      message: error.message || 'خطأ في واجهة العرض',
      technical_details: details,
    });
  }

  private handleCopy = async () => {
    const text = `خطأ في إنجزلي كافيه:\n${this.state.message}\n\n${this.state.details}`;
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

    return (
      <div
        dir="rtl"
        style={{
          minHeight: '100vh',
          display: 'grid',
          placeItems: 'center',
          padding: 24,
          background: 'var(--ids-canvas, #0f1115)',
          color: 'var(--ids-text, #f5f5f5)',
        }}
      >
        <div
          style={{
            maxWidth: 540,
            width: '100%',
            padding: 24,
            borderRadius: 16,
            border: '1px solid var(--ids-border, rgba(255,255,255,0.12))',
            background: 'var(--ids-surface, #171a21)',
            display: 'grid',
            gap: 14,
          }}
        >
          <h2 style={{ margin: 0, fontSize: 20 }}>حدث خطأ غير متوقع في النظام</h2>
          <p style={{ margin: 0, opacity: 0.8, fontSize: 14, lineHeight: 1.6 }}>
            تم تسجيل تفاصيل العطل تلقائياً لإرساله للدعم الفني. يمكنك نسخ التفاصيل أو إعادة تحميل الصفحة للمتابعة.
          </p>
          <div
            dir="ltr"
            style={{
              padding: 12,
              borderRadius: 10,
              background: 'rgba(239,68,68,0.08)',
              border: '1px solid rgba(239,68,68,0.3)',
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
                background: 'var(--ids-accent, #c89b3c)',
                color: '#111',
                fontWeight: 700,
                cursor: 'pointer',
              }}
            >
              إعادة تحميل النظام
            </button>
            <button
              type="button"
              onClick={() => void this.handleCopy()}
              style={{
                padding: '10px 16px',
                borderRadius: 10,
                border: '1px solid var(--ids-border, rgba(255,255,255,0.2))',
                background: 'transparent',
                color: 'inherit',
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              {this.state.copied ? 'تم نسخ التفاصيل' : 'نسخ تفاصيل العطل'}
            </button>
          </div>
        </div>
      </div>
    );
  }
}
