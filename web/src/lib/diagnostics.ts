import { apiClient, type SystemErrorReport } from './api';

let installed = false;
const recentFingerprints = new Map<string, number>();
const DEDUPE_WINDOW_MS = 15_000;

function shouldSend(key: string): boolean {
  const now = Date.now();
  const prev = recentFingerprints.get(key) ?? 0;
  if (now - prev < DEDUPE_WINDOW_MS) return false;
  recentFingerprints.set(key, now);
  if (recentFingerprints.size > 100) {
    const oldest = recentFingerprints.keys().next().value;
    if (oldest) recentFingerprints.delete(oldest);
  }
  return true;
}

export function clientInfoString(): string {
  const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
  const size =
    typeof window !== 'undefined' ? `${window.innerWidth}x${window.innerHeight}` : '';
  return `${size} ${ua}`.trim().slice(0, 240);
}

export async function reportClientErrorSilently(input: {
  error_code?: string;
  module?: string;
  title: string;
  message: string;
  technical_details?: string;
}): Promise<void> {
  const key = `${input.module ?? 'ui'}:${input.title}:${input.message.slice(0, 80)}`;
  if (!shouldSend(key)) return;
  try {
    await apiClient.reportSystemError({
      error_code: input.error_code ?? 'frontend_runtime_error',
      severity: 'error',
      source: 'frontend',
      module: input.module ?? 'ui',
      title: input.title,
      message: input.message,
      technical_details: input.technical_details,
      client_info: clientInfoString(),
    });
  } catch {
    // Best-effort only: avoid recursive reporting loops
  }
}

export function installGlobalErrorCapture(): void {
  if (installed || typeof window === 'undefined') return;
  installed = true;

  window.addEventListener('error', (event) => {
    const message = event.message || 'خطأ غير متوقع في الواجهة';
    const stack =
      event.error instanceof Error ? event.error.stack ?? event.error.message : String(event.error ?? '');
    const location = event.filename
      ? `${event.filename}:${event.lineno}:${event.colno}`
      : '';
    void reportClientErrorSilently({
      error_code: 'window_onerror',
      module: 'frontend',
      title: 'خطأ برمجي غير معالج في الواجهة',
      message,
      technical_details: [location, stack].filter(Boolean).join('\n'),
    });
  });

  window.addEventListener('unhandledrejection', (event) => {
    const reason = event.reason;
    const message =
      reason instanceof Error
        ? reason.message
        : typeof reason === 'string'
          ? reason
          : 'وعد برمجي مرفوض بدون معالجة';
    const stack = reason instanceof Error ? reason.stack ?? '' : '';
    void reportClientErrorSilently({
      error_code: 'unhandled_promise_rejection',
      module: 'frontend',
      title: 'خطأ غير معالج أثناء تنفيذ عملية',
      message,
      technical_details: stack,
    });
  });
}

export function formatDiagnosticSummaryText(reports: SystemErrorReport[]): string {
  const unresolved = reports.filter((r) => !r.is_resolved);
  const sample = (unresolved.length > 0 ? unresolved : reports).slice(0, 15);
  const lines: string[] = [
    '=== تقرير أعطال إنجزلي كافيه ===',
    `تاريخ الإنشاء: ${new Date().toLocaleString('ar-EG')}`,
    `إجمالي السجلات: ${reports.length} | غير محلولة: ${unresolved.length}`,
    '',
  ];
  for (const r of sample) {
    lines.push(
      `[#${r.id}] ${r.severity.toUpperCase()} | ${r.source}/${r.module} | ${r.created_at}`,
      `العنوان: ${r.title}`,
      `الرسالة: ${r.message}`,
    );
    if (r.endpoint) {
      lines.push(`المسار: ${r.http_method ?? ''} ${r.endpoint} (${r.http_status ?? '—'})`);
    }
    if (r.technical_details) {
      lines.push(`التفاصيل: ${r.technical_details.slice(0, 500)}`);
    }
    lines.push('---');
  }
  return lines.join('\n');
}
