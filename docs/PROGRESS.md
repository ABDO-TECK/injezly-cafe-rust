# سجل تقدم المشروع — Injezly Cafe Rust

## الحالة الحالية
- **الإصدار الحالي:** `v0.1.0-alpha.0`
- **المرحلة المكتملة:** المرحلة 0 — التأسيس، الـ Cargo Workspace، مرجع الهوية البصرية، وخطوط البناء CI/CD
- **الخطوة القادمة:** المرحلة 1 (`v0.1.0-alpha.1`) — مخطط قاعدة بيانات PostgreSQL (27 جدولاً)، البذور الافتراضية، والمصادقة وحماية العزل

---

## سجل المراحل

### المرحلة 0 (`v0.1.0-alpha.0`) — التأسيس والمزامنة الأولى
- **ما تم تنفيذه:**
  - إنشاء المستودع المستقل `c:\xampp\htdocs\injezly_cafe_rust` وربطه بالمستودع الخاص `ABDO-TECK/injezly-cafe-rust` على GitHub.
  - نسخ حزمة الهوية البصرية المعتمدة بالكامل دون تعديل إلى `design-reference/Injezly-Industrial-Pro/`.
  - إنشاء `Cargo Workspace` مكون من 5 وحدات: `cafe-domain` (الـ 10 Enums وآلة حالات الطلبات وحسابات `rust_decimal`)، `cafe-db` (تهيئة `sqlx::PgPool` لقاعدة PostgreSQL)، `cafe-api` (خادم Axum ومساري `/api/v1/health` و`/api/v1/meta/enums`)، `cafe-server` (خادم مستقل)، و`cafe-desktop` (غلاف Tauri v2 مع أيقونات التطبيق).
  - بناء هيكل الواجهة الموحدة `web/` بـ React 19 + TypeScript + متغيرات IIDS v1.0 (`tokens.css`) مع شاشة الحالة والربط المباشر بـ `/api/v1/health`.
  - إعداد GitHub Actions (`ci.yml` للفحص والاختبار مع PostgreSQL 16 + `release.yml` لبناء `cafe-server.exe` وحزم Tauri v2 تلقائياً عند كل Tag).
- **أين توقفنا:**
  - جاهز لبدء المرحلة 1 (`v0.1.0-alpha.1`).
