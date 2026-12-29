# اختبارات الضغط والأداء — Injezly Cafe Rust (`k6`)

يوفر هذا المجلد سيناريوهات اختبار ضغط وأداء جاهزة باستخدام [k6](https://k6.io/) لاختبار تحمل نقاط النهاية الأساسية (`health`, `catalog`, `orders`, `kds`, واختيارياً `checkout`).

## ضوابط الأمان
- الهدف الافتراضي هو الخادم المحلي `http://127.0.0.1:8080`.
- يرفض السكربت أي عنوان خارجي ما لم يُمرَّر `ALLOW_REMOTE=true` صراحةً.
- **ابدأ دائماً بوضع `smoke`** (`2 VUs`) قبل أي اختبار ضغط أو ذروة.
- **لا تفعّل `K6_WRITE=true` على قاعدة بيانات عميل حقيقية** — استخدم قاعدة بيانات محلية أو تجريبية (`staging`) فقط.

## التشغيل

```powershell
# 1) فحص أولي سريع (قراءة فقط — آمن)
k6 run tests/load/pos_stress.js

# 2) حمل يومي مرتفع (25 مستخدم متزامن)
k6 run -e K6_MODE=load tests/load/pos_stress.js

# 3) اختبار ضغط تصاعدي (حتى 100 مستخدم متزامن)
k6 run -e K6_MODE=stress tests/load/pos_stress.js

# 4) اختبار ذروة مفاجئة (حتى 150 مستخدم متزامن)
k6 run -e K6_MODE=spike tests/load/pos_stress.js

# 5) تفعيل عمليات البيع الفعلي (على قاعدة بيانات تجريبية فقط!)
k6 run -e K6_MODE=load -e K6_WRITE=true tests/load/pos_stress.js
```

## معايير النجاح الافتراضية
- `http_req_duration`: `p(95) < 500ms`
- `http_req_failed`: `< 1%`
- `checks`: `> 99%`
