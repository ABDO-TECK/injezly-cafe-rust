# Injezly AI Proxy (Official Cloudflare Worker)

بوابة رسمية خفيفة لاستيراد المنيو الذكي باستخدام **Google Gemini API الرسمي** دون الحاجة لأن يقوم كل عميل بإعداد مفتاح API بنفسه.

- يستخدم الموديل الرسمي `gemini-helium` مع تحوّل تلقائي إلى `gemini-3.5-flash-lite` عند الضغط.
- يطبّق حصة استخدام عادلة يومياً لكل جهاز عبر `X-Injezly-Machine-Code` (الافتراضي: 25 عملية يومياً).
- يعيد رسائل خطأ واضحة بالعربية والإنجليزية.
- لا يعتمد على أي حسابات غير رسمية أو طرق مخالفة لسياسات Google.

## خطوات النشر (3 أوامر فقط)

```bash
cd services/injezly-ai-proxy
npm install
npx wrangler secret put GEMINI_API_KEY
npx wrangler deploy
```

> اختيارياً لحماية إضافية، يمكنك ضبط رمز عملاء مشترك:
> ```bash
> npx wrangler secret put PROXY_CLIENT_TOKEN
> ```

بعد النشر ستحصل على رابط مثل:
`https://injezly-ai-proxy.<your-subdomain>.workers.dev`

ضعه في:
- إعدادات المالك ← الذكاء الاصطناعي والمنيو ← اختيار **Injezly AI Proxy**، أو
- متغير البيئة `INJEZLY_AI_PROXY_URL` عند تشغيل الخادم أو تطبيق سطح المكتب.
