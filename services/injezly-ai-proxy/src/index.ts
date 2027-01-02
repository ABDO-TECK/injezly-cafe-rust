export interface Env {
  GEMINI_API_KEY: string;
  PROXY_CLIENT_TOKEN?: string;
  GEMINI_MODEL?: string;
  GEMINI_FALLBACK_MODEL?: string;
  DAILY_LIMIT_PER_DEVICE?: string;
  DAILY_LIMIT_PER_IP?: string;
  MAX_PAYLOAD_BYTES?: string;
}

interface IncomingFile {
  mime_type: string;
  data_base64: string;
  filename?: string;
}

interface AnalyzePayload {
  ping?: boolean;
  prompt?: string;
  files?: IncomingFile[];
  raw_text?: string | null;
  language_hint?: string | null;
  ui_lang?: string | null;
  schema?: Record<string, unknown>;
}

const GEMINI_INTERACTIONS_URL =
  'https://generativelanguage.googleapis.com/v1beta/interactions';
const GEMINI_API_REVISION = '2026-05-20';
const DEFAULT_MAX_PAYLOAD_BYTES = 18 * 1024 * 1024;
const SAFE_MACHINE_CODE_RE = /^[A-Za-z0-9._:-]{1,128}$/;

function timingSafeEqualString(a: string, b: string): boolean {
  const enc = new TextEncoder();
  const ab = enc.encode(a);
  const bb = enc.encode(b);
  const maxLen = Math.max(ab.length, bb.length);
  let diff = ab.length ^ bb.length;
  for (let i = 0; i < maxLen; i++) {
    diff |= (ab[i] ?? 0) ^ (bb[i] ?? 0);
  }
  return diff === 0;
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff',
    },
  });
}

function localizedError(
  status: number,
  error: string,
  messageAr: string,
  messageEn: string,
): Response {
  return jsonResponse({ error, message_ar: messageAr, message_en: messageEn }, status);
}

function extractGeminiText(data: Record<string, unknown>): string | null {
  if (typeof data.output_text === 'string' && data.output_text.trim()) {
    return data.output_text;
  }
  const outputs = data.outputs;
  if (Array.isArray(outputs)) {
    for (let i = outputs.length - 1; i >= 0; i--) {
      const text = (outputs[i] as Record<string, unknown>)?.text;
      if (typeof text === 'string' && text.trim()) return text;
    }
  }
  const steps = data.steps;
  if (Array.isArray(steps)) {
    for (let i = steps.length - 1; i >= 0; i--) {
      const step = steps[i] as Record<string, unknown>;
      if (Array.isArray(step?.content)) {
        for (let j = step.content.length - 1; j >= 0; j--) {
          const text = (step.content[j] as Record<string, unknown>)?.text;
          if (typeof text === 'string' && text.trim()) return text;
        }
      }
      if (typeof step?.text === 'string' && step.text.trim()) {
        return step.text;
      }
    }
  }
  const candidates = data.candidates;
  if (Array.isArray(candidates) && candidates[0]) {
    const content = (candidates[0] as Record<string, unknown>).content as
      | Record<string, unknown>
      | undefined;
    const parts = content?.parts;
    if (Array.isArray(parts)) {
      for (const p of parts) {
        const text = (p as Record<string, unknown>)?.text;
        if (typeof text === 'string' && text.trim()) return text;
      }
    }
  }
  return null;
}

async function checkAndIncrementDailyQuota(
  deviceKey: string,
  limit: number,
  ctx: ExecutionContext,
): Promise<{ allowed: boolean; used: number }> {
  if (limit <= 0) return { allowed: true, used: 0 };
  const today = new Date().toISOString().slice(0, 10);
  const safeKey = encodeURIComponent(deviceKey.slice(0, 96));
  const cacheUrl = new URL(`https://quota.injezly.internal/v1/${today}/${safeKey}`);
  const cache = caches.default;
  const existing = await cache.match(cacheUrl);
  let count = 0;
  if (existing) {
    const text = await existing.text();
    const parsed = Number.parseInt(text, 10);
    if (Number.isFinite(parsed) && parsed > 0) count = parsed;
  }
  if (count >= limit) {
    return { allowed: false, used: count };
  }
  const nextCount = count + 1;
  const putPromise = cache.put(
    cacheUrl,
    new Response(String(nextCount), {
      headers: {
        'content-type': 'text/plain',
        'cache-control': 'max-age=86400',
      },
    }),
  );
  ctx.waitUntil(putPromise);
  return { allowed: true, used: nextCount };
}

function defaultMenuSchema(): Record<string, unknown> {
  return {
    type: 'object',
    properties: {
      categories: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            name: { type: 'string' },
            name_ar: { type: 'string' },
            name_en: { type: 'string' },
            description: { type: 'string' },
          },
          required: ['name'],
        },
      },
      products: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            name: { type: 'string' },
            description: { type: 'string' },
            category_name: { type: 'string' },
            price: { type: 'number' },
            use_variants: { type: 'boolean' },
            variants: {
              type: 'array',
              items: {
                type: 'object',
                properties: {
                  size: { type: 'string' },
                  price: { type: 'number' },
                },
                required: ['size', 'price'],
              },
            },
            requires_barista: { type: 'boolean' },
            warning: { type: 'string' },
          },
          required: ['name'],
        },
      },
      modifier_groups: {
        type: 'array',
        items: {
          type: 'object',
          properties: {
            name: { type: 'string' },
            selection_mode: { type: 'string' },
            is_required: { type: 'boolean' },
            category_names: { type: 'array', items: { type: 'string' } },
            product_names: { type: 'array', items: { type: 'string' } },
            options: {
              type: 'array',
              items: {
                type: 'object',
                properties: {
                  name: { type: 'string' },
                  price: { type: 'number' },
                },
                required: ['name', 'price'],
              },
            },
          },
          required: ['name', 'options'],
        },
      },
      warnings: { type: 'array', items: { type: 'string' } },
    },
    required: ['categories', 'products', 'modifier_groups', 'warnings'],
  };
}

async function callGeminiModel(
  apiKey: string,
  model: string,
  inputParts: Array<Record<string, unknown>>,
  schema: Record<string, unknown>,
): Promise<Response> {
  return fetch(GEMINI_INTERACTIONS_URL, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      'x-goog-api-key': apiKey,
      'Api-Revision': GEMINI_API_REVISION,
    },
    body: JSON.stringify({
      model,
      input: inputParts,
      response_format: {
        type: 'text',
        mime_type: 'application/json',
        schema,
      },
    }),
  });
}

export default {
  async fetch(
    request: Request,
    env: Env,
    ctx: ExecutionContext,
  ): Promise<Response> {
    const url = new URL(request.url);

    if (request.method === 'GET' && (url.pathname === '/health' || url.pathname === '/')) {
      return jsonResponse({
        ok: true,
        service: 'injezly-ai-proxy',
        model: env.GEMINI_MODEL || 'gemini-helium',
        fallback_model: env.GEMINI_FALLBACK_MODEL || 'gemini-3.5-flash-lite',
        configured: Boolean(env.GEMINI_API_KEY && env.GEMINI_API_KEY.trim()),
      });
    }

    if (request.method !== 'POST' || (url.pathname !== '/' && url.pathname !== '/analyze')) {
      return localizedError(
        404,
        'not_found',
        'المسار غير موجود في خادم Injezly AI Proxy',
        'Endpoint not found on Injezly AI Proxy',
      );
    }

    if (!env.GEMINI_API_KEY || !env.GEMINI_API_KEY.trim()) {
      return localizedError(
        503,
        'missing_server_key',
        'خادم Injezly AI Proxy غير مزوّد بمفتاح GEMINI_API_KEY بعد',
        'Injezly AI Proxy is missing GEMINI_API_KEY secret',
      );
    }

    if (env.PROXY_CLIENT_TOKEN && env.PROXY_CLIENT_TOKEN.trim()) {
      const authHeader = request.headers.get('authorization') || '';
      const expected = `Bearer ${env.PROXY_CLIENT_TOKEN.trim()}`;
      if (!timingSafeEqualString(authHeader, expected)) {
        return localizedError(
          401,
          'unauthorized',
          'رمز الوصول إلى Injezly AI Proxy غير صحيح',
          'Invalid Injezly AI Proxy client token',
        );
      }
    }

    const maxBytes =
      Number.parseInt(env.MAX_PAYLOAD_BYTES || String(DEFAULT_MAX_PAYLOAD_BYTES), 10) ||
      DEFAULT_MAX_PAYLOAD_BYTES;
    const contentLength = Number.parseInt(request.headers.get('content-length') || '0', 10);
    if (contentLength > maxBytes) {
      return localizedError(
        413,
        'payload_too_large',
        'حجم الصور المرفوعة أكبر من الحد المسموح — قلّل عدد الصفحات وحاول مجدداً',
        'Uploaded files exceed proxy size limit — reduce page count and try again',
      );
    }

    let payload: AnalyzePayload;
    try {
      const rawText = await request.text();
      const rawByteLength = new TextEncoder().encode(rawText).byteLength;
      if (rawByteLength > maxBytes) {
        return localizedError(
          413,
          'payload_too_large',
          'حجم الصور المرفوعة أكبر من الحد المسموح — قلّل عدد الصفحات وحاول مجدداً',
          'Uploaded files exceed proxy size limit — reduce page count and try again',
        );
      }
      payload = JSON.parse(rawText) as AnalyzePayload;
    } catch {
      return localizedError(
        400,
        'invalid_json',
        'صيغة الطلب غير صالحة',
        'Invalid JSON request body',
      );
    }

    if (payload.ping) {
      return jsonResponse({
        ok: true,
        model: env.GEMINI_MODEL || 'gemini-helium',
        fallback_model: env.GEMINI_FALLBACK_MODEL || 'gemini-3.5-flash-lite',
        message_ar: 'بوابة Injezly AI Proxy متصلة وجاهزة',
        message_en: 'Injezly AI Proxy is online and ready',
      });
    }

    const files = Array.isArray(payload.files) ? payload.files : [];
    if (files.length > 8) {
      return localizedError(
        422,
        'too_many_files',
        'الحد الأقصى هو 8 ملفات في التحليل الواحد',
        'Maximum 8 files are allowed per analysis',
      );
    }

    const clientIp =
      request.headers.get('cf-connecting-ip')?.trim() || 'unknown-ip';
    const rawMachineCode = request.headers.get('x-injezly-machine-code')?.trim() || '';
    const safeMachineCode = SAFE_MACHINE_CODE_RE.test(rawMachineCode)
      ? rawMachineCode
      : clientIp;
    const dailyLimit = Number.parseInt(env.DAILY_LIMIT_PER_DEVICE || '25', 10) || 25;
    const dailyIpLimit = Number.parseInt(env.DAILY_LIMIT_PER_IP || '60', 10) || 60;

    const ipQuota = await checkAndIncrementDailyQuota(`ip:${clientIp}`, dailyIpLimit, ctx);
    if (!ipQuota.allowed) {
      return localizedError(
        429,
        'ip_daily_quota_exceeded',
        `تم استهلاك الحصة اليومية المسموح بها لهذه الشبكة (${dailyIpLimit} عملية يومياً) — جرّب غداً أو أضف مفتاح Gemini الخاص بك`,
        `Daily fair-use network quota reached (${dailyIpLimit}/day) — try tomorrow or add your own Gemini API key`,
      );
    }

    const quota = await checkAndIncrementDailyQuota(`device:${safeMachineCode}`, dailyLimit, ctx);
    if (!quota.allowed) {
      return localizedError(
        429,
        'daily_quota_exceeded',
        `تم استهلاك الحصة اليومية المجانية لهذا الجهاز (${dailyLimit} عملية يومياً) — جرّب غداً أو أضف مفتاح Gemini الخاص بك`,
        `Daily fair-use quota reached for this device (${dailyLimit}/day) — try tomorrow or add your own Gemini API key`,
      );
    }

    const uiLang = (
      payload.ui_lang ||
      request.headers.get('x-injezly-lang') ||
      'ar'
    )
      .toLowerCase()
      .startsWith('en')
      ? 'en'
      : 'ar';

    const inputParts: Array<Record<string, unknown>> = [];
    for (const f of files) {
      const mime = (f.mime_type || '').trim().toLowerCase();
      if (!['image/jpeg', 'image/png', 'image/webp', 'application/pdf'].includes(mime)) {
        return localizedError(
          422,
          'unsupported_mime',
          `نوع ملف غير مدعوم: ${mime}`,
          `Unsupported file type: ${mime}`,
        );
      }
      inputParts.push({
        type: mime === 'application/pdf' ? 'document' : 'image',
        data: (f.data_base64 || '').replace(/[\r\n]/g, ''),
        mime_type: mime,
      });
    }

    const langRule =
      uiLang === 'en'
        ? "Write all 'warnings' and per-product 'warning' fields strictly in English."
        : "اكتب جميع الملاحظات داخل 'warnings' وحقل 'warning' لكل صنف باللغة العربية فقط.";
    const prompt =
      (payload.prompt || 'Extract all cafe menu categories, products, prices, variants, and modifier groups as JSON.') +
      `\n${langRule}`;
    inputParts.push({ type: 'text', text: prompt });

    const schema = payload.schema || defaultMenuSchema();
    const primaryModel = env.GEMINI_MODEL || 'gemini-helium';
    const fallbackModel = env.GEMINI_FALLBACK_MODEL || 'gemini-3.5-flash-lite';

    let resp = await callGeminiModel(env.GEMINI_API_KEY, primaryModel, inputParts, schema);
    if (!resp.ok && [429, 500, 502, 503, 504].includes(resp.status) && fallbackModel !== primaryModel) {
      resp = await callGeminiModel(env.GEMINI_API_KEY, fallbackModel, inputParts, schema);
    }

    if (!resp.ok) {
      if (resp.status === 429) {
        return localizedError(
          429,
          'provider_rate_limited',
          'الخدمة مشغولة حالياً بسبب كثرة الطلبات — انتظر لحظة وحاول مجدداً',
          'AI service is temporarily rate-limited — please retry in a moment',
        );
      }
      if (resp.status === 401 || resp.status === 403) {
        return localizedError(
          502,
          'provider_auth_failed',
          'فشل توثيق مفتاح Gemini في الخادم المركزي',
          'Upstream Gemini API authentication failed on proxy server',
        );
      }
      return localizedError(
        502,
        'provider_error',
        `تعذر تحليل المنيو عبر مزوّد الذكاء الاصطناعي (HTTP ${resp.status})`,
        `Upstream AI provider failed to analyze menu (HTTP ${resp.status})`,
      );
    }

    const geminiJson = (await resp.json()) as Record<string, unknown>;
    const extracted = extractGeminiText(geminiJson);
    if (!extracted) {
      return localizedError(
        502,
        'empty_ai_response',
        'لم يرجع محرك الذكاء الاصطناعي نتائج واضحة من الصور',
        'AI engine returned no structured menu data',
      );
    }

    return new Response(extracted, {
      status: 200,
      headers: {
        'content-type': 'application/json; charset=utf-8',
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
        'x-injezly-quota-used': String(quota.used),
      },
    });
  },
};
