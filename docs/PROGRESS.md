# سجل تقدم المشروع — Injezly Cafe Rust

## الحالة الحالية
- **الإصدار الحالي:** `v0.1.0-alpha.0` (Pre-release منشور على GitHub)
- **المستودع الخاص:** `https://github.com/ABDO-TECK/injezly-cafe-rust`
- **المسار المحلي المتزامن:** `c:\xampp\htdocs\injezly_cafe_rust`
- **المرحلة المكتملة:** المرحلة 0 — التأسيس، Cargo Workspace، مرجع الهوية البصرية، وخطوط البناء CI/CD
- **الخطوة القادمة:** المرحلة 1 (`v0.1.0-alpha.1`) — مخطط قاعدة بيانات PostgreSQL (27 جدولاً مع إصلاحات التكامل)، البذور الافتراضية، المصادقة (`bcrypt` ← `Argon2id`)، الصلاحيات، وعزل الفروع

---

## سجل المراحل

### المرحلة 0 (`v0.1.0-alpha.0`) — التأسيس والمزامنة الأولى ✅
- **ما تم تنفيذه:**
  - إنشاء المجلد المستقل `c:\xampp\htdocs\injezly_cafe_rust` وربطه بالمستودع الخاص `ABDO-TECK/injezly-cafe-rust` على GitHub.
  - نقل حزمة الهوية البصرية المعتمدة بالكامل دون تعديل إلى `design-reference/Injezly-Industrial-Pro/`.
  - إنشاء `Cargo Workspace` مكون من 5 وحدات:
    - `cafe-domain`: جميع الـ 10 Enums المطابقة للنظام، وآلة حالات الطلبات (`OrderStatus::can_transition_to`)، وحسابات الفواتير الدقيقة بـ `rust_decimal` مع اختبارات الوحدة.
    - `cafe-db`: مسبح اتصالات `SQLx PostgreSQL` وفحص الصحة `SELECT 1`.
    - `cafe-api`: خادم `Axum 0.8` مع مساري `/api/v1/health` و`/api/v1/meta/enums` ورؤوس الأمان وتقديم ملفات الواجهة.
    - `cafe-server`: الخادم المستقل (`0.0.0.0:8080`).
    - `cafe-desktop`: تطبيق سطح المكتب `Tauri v2` (Windows Master Node) الذي يشغل خادم Axum للشبكة المحلية في الخلفية مع أيقونات المشروع.
  - بناء هيكل الواجهة الموحدة `web/` (`React 19 + TypeScript + Vite 6`) باستخدام متغيرات `Injezly Industrial Design System (IIDS v1.0)` ودعم `RTL/LTR`.
  - إعداد مساري GitHub Actions:
    - `ci.yml`: فحص React/TypeScript، و`cargo clippy` و`cargo test` مع خدمة `PostgreSQL 16`، و`cargo fmt`، وفحص بناء `cafe-desktop` على Windows.
    - `release.yml`: بناء ونشر تلقائي عند دفع أي وسم `v*` (بناء `NSIS` لـ `alpha/beta` و`NSIS + MSI` لـ `stable`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `46874270834`: نجحت جميع الوظائف الثلاث (`Frontend`, `Rust Workspace + PostgreSQL Tests`, `Tauri v2 Desktop Check`).
  - `Release Build` Run `46874278557` للوسم `v0.1.0-alpha.0`: نجح ونُشرت المخرجات التالية على GitHub Releases:
    - `Injezly.Cafe_0.1.0-alpha.0_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (الملف التنفيذي لتطبيق سطح المكتب)
    - `cafe-server.exe` (خادم الشبكة المحلية المستقل)
- **أين توقفنا:**
  - تم إغلاق المرحلة 0 بالكامل مع تزامن تام بين النسخة المحلية وGitHub (`v0.1.0-alpha.0`).
- **الخطوة القادمة (`v0.1.0-alpha.1`):**
  - كتابة ترحيلات PostgreSQL الكاملة (27 جدولاً مع إصلاحات المخطط: `invoices.updated_at`، قيد `UNIQUE` للمخزون، المفاتيح الأجنبية الناقصة)، وبناء نظام البذور (Seeders) والمصادقة (`bcrypt -> Argon2id`) والجلسات وعزل الفروع وبصمة العتاد والساعة الرتيبة.
