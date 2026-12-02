import { useEffect, useState } from 'react';

interface HealthPayload {
  status: string;
  service: string;
  version: string;
  engine: string;
  database: string;
}

const ALPHA_STAGES = [
  { id: '0', version: 'v0.1.0-alpha.0', nameAr: 'التأسيس، Rust Workspace، وCI/CD', nameEn: 'Foundation, Workspace & CI/CD', status: 'done' },
  { id: '1', version: 'v0.1.0-alpha.1', nameAr: 'قاعدة PostgreSQL (27 جدولاً) والمصادقة', nameEn: 'PostgreSQL Schema & Auth', status: 'active' },
  { id: '2', version: 'v0.1.0-alpha.2', nameAr: 'مكونات IIDS الموحدة وتسجيل الدخول', nameEn: 'IIDS Shared Kit & Login', status: 'pending' },
  { id: '3', version: 'v0.1.0-alpha.3', nameAr: 'الشريحة الأولى: الكاشير والفواتير', nameEn: 'Cashier POS Vertical Slice', status: 'pending' },
  { id: '4', version: 'v0.1.0-alpha.4', nameAr: 'النادل والمطبخ اللحظي WebSockets', nameEn: 'Waiter, Floor & Live KDS', status: 'pending' },
  { id: '5', version: 'v0.1.0-alpha.5', nameAr: 'لوحة مدير الفرع والمخزون', nameEn: 'Branch Manager & Inventory', status: 'pending' },
  { id: '6', version: 'v0.1.0-alpha.6', nameAr: 'لوحة المالك، التقارير، والنسخ المشفر', nameEn: 'Owner, Reports & Encrypted Backups', status: 'pending' },
  { id: '7', version: 'v0.1.0-alpha.7', nameAr: 'الطباعة الحرارية ESC/POS وتغليف Tauri', nameEn: 'Native ESC/POS & Tauri Bundle', status: 'pending' },
] as const;

export function App() {
  const [lang, setLang] = useState<'ar' | 'en'>('ar');
  const [health, setHealth] = useState<HealthPayload | null>(null);
  const [healthError, setHealthError] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
  }, [lang]);

  async function refreshHealth() {
    setHealthError(null);
    try {
      const res = await fetch('/api/v1/health');
      const data = (await res.json()) as HealthPayload;
      setHealth(data);
    } catch {
      setHealthError(
        lang === 'ar'
          ? 'خادم Rust المحلي غير مشغّل حالياً (يعمل تلقائياً عند تشغيل cafe-server أو cafe-desktop).'
          : 'Local Rust server is offline (starts automatically via cafe-server or cafe-desktop).',
      );
    }
  }

  useEffect(() => {
    void refreshHealth();
  }, []);

  const isAr = lang === 'ar';

  return (
    <div className="ids-shell">
      <aside className="ids-rail" aria-label={isAr ? 'التنقل الرئيسي' : 'Primary Navigation'}>
        <svg width="34" height="34" viewBox="0 0 32 32" aria-hidden="true">
          <rect width="32" height="32" rx="7" fill="#FF783E" />
          <path
            fill="none"
            stroke="#171211"
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeLinejoin="round"
            d="M8 10h13v10a6.5 6.5 0 0 1-13 0zM21 12h3a3 3 0 0 1 0 6h-3M6 27h19M14 3l-3 5h6l-3 5"
          />
        </svg>

        <button type="button" className="ids-rail-btn" aria-current="page">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.65" aria-hidden="true">
            <rect x="3" y="3" width="18" height="18" rx="2" />
            <path d="M3 9h18M9 9v12" />
          </svg>
          <span>{isAr ? 'التأسيس' : 'Boot'}</span>
        </button>
      </aside>

      <div className="ids-main">
        <header className="ids-topbar">
          <div className="ids-brand">
            <div>
              <div className="ids-wordmark">injezly. cafe</div>
              <div className="ids-eyebrow">
                {isAr ? 'نواة Rust + PostgreSQL + Industrial Pro v1.0' : 'RUST + POSTGRESQL + INDUSTRIAL PRO V1.0'}
              </div>
            </div>
          </div>

          <div className="ids-actions">
            <span className="ids-badge ids-badge-warn ids-num">v0.1.0-alpha.1</span>
            <button
              type="button"
              className="ids-btn-secondary"
              onClick={() => setLang((prev) => (prev === 'ar' ? 'en' : 'ar'))}
            >
              {isAr ? 'English (LTR)' : 'العربية (RTL)'}
            </button>
            <button type="button" className="ids-btn-primary" onClick={() => void refreshHealth()}>
              {isAr ? 'فحص الخادم' : 'Check API'}
            </button>
          </div>
        </header>

        <main className="ids-content">
          <section className="ids-grid-2">
            <div className="ids-panel">
              <h1 style={{ fontSize: 20, marginBottom: 8 }}>
                {isAr ? 'المرحلة 0: تأسيس نظام Rust' : 'Stage 0: Rust Foundation'}
              </h1>
              <p style={{ color: 'var(--ids-muted)', marginBottom: 14 }}>
                {isAr
                  ? 'هذه الواجهة هي الهيكل الأولي الموحد المبني بمتغيرات IIDS v1.0 المعتمدة من مجلد Injezly-Industrial-Pro.'
                  : 'Unified React 19 shell built directly on the approved IIDS v1.0 semantic design tokens.'}
              </p>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <span className="ids-badge ids-badge-info">Axum 0.8</span>
                <span className="ids-badge ids-badge-info">SQLx PostgreSQL</span>
                <span className="ids-badge ids-badge-info">Tauri v2</span>
              </div>
            </div>

            <div className="ids-panel">
              <h2 style={{ fontSize: 16, marginBottom: 10 }}>
                {isAr ? 'حالة الاتصال بالخادم (/api/v1/health)' : 'Backend Health (/api/v1/health)'}
              </h2>
              {health ? (
                <div style={{ display: 'grid', gap: 6 }}>
                  <div>
                    <span style={{ color: 'var(--ids-muted)' }}>{isAr ? 'الحالة: ' : 'Status: '}</span>
                    <span className="ids-badge ids-badge-ok">{health.status}</span>
                  </div>
                  <div>
                    <span style={{ color: 'var(--ids-muted)' }}>{isAr ? 'المحرك: ' : 'Engine: '}</span>
                    <span className="ids-num">{health.engine}</span>
                  </div>
                  <div>
                    <span style={{ color: 'var(--ids-muted)' }}>{isAr ? 'قاعدة البيانات: ' : 'Database: '}</span>
                    <span className="ids-num">{health.database}</span>
                  </div>
                </div>
              ) : (
                <p style={{ color: 'var(--ids-muted)' }}>{healthError}</p>
              )}
            </div>
          </section>

          <section className="ids-panel" style={{ overflowX: 'auto' }}>
            <h2 style={{ fontSize: 16, marginBottom: 12 }}>
              {isAr ? 'مراحل التحول إلى Rust (Alpha)' : 'Rust Migration Stages (Alpha)'}
            </h2>
            <table className="ids-table">
              <thead>
                <tr>
                  <th>#</th>
                  <th>{isAr ? 'الإصدار' : 'Version'}</th>
                  <th>{isAr ? 'المرحلة' : 'Stage'}</th>
                  <th>{isAr ? 'الحالة' : 'Status'}</th>
                </tr>
              </thead>
              <tbody>
                {ALPHA_STAGES.map((stage) => (
                  <tr key={stage.id}>
                    <td className="ids-num">{stage.id}</td>
                    <td className="ids-num">{stage.version}</td>
                    <td>{isAr ? stage.nameAr : stage.nameEn}</td>
                    <td>
                      <span
                        className={`ids-badge ${stage.status === 'pending' ? 'ids-badge-warn' : 'ids-badge-ok'}`}
                      >
                        {stage.status === 'done'
                          ? isAr
                            ? 'مكتمل'
                            : 'Complete'
                          : stage.status === 'active'
                            ? isAr
                              ? 'مكتمل (المرحلة الحالية)'
                              : 'Complete (Current)'
                            : isAr
                              ? 'قادم'
                              : 'Planned'}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        </main>
      </div>
    </div>
  );
}
