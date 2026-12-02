# سجل تقدم المشروع — Injezly Cafe Rust

## الحالة الحالية
- **الإصدار الحالي:** `v0.1.0-alpha.1` (Pre-release منشور على GitHub)
- **المستودع الخاص:** `https://github.com/ABDO-TECK/injezly-cafe-rust`
- **المسار المحلي المتزامن:** `c:\xampp\htdocs\injezly_cafe_rust`
- **المرحلة المكتملة:** المرحلة 1 — مخطط قاعدة بيانات PostgreSQL (27 جدولاً)، نواة الأمان `cafe-security`، المصادقة (`bcrypt` ← `Argon2id`)، الصلاحيات، وعزل الفروع
- **الخطوة القادمة:** المرحلة 2 (`v0.1.0-alpha.2`) — مكونات الهوية البصرية المشتركة (IIDS v1.0) وشاشة تسجيل الدخول وتفعيل النظام المتصلة بخادم Rust

---

## سجل المراحل

### المرحلة 1 (`v0.1.0-alpha.1`) — مخطط قاعدة البيانات ونواة الأمان والمصادقة ✅
- **ما تم تنفيذه:**
  - **وحدة الأمان الجديدة (`crates/cafe-security`):**
    - تجزئة كلمات المرور عبر `Argon2id` (`hash_password`) مع التحقق الشفاف والترقية التلقائية لتجزئات Laravel القديمة `$2y$` (`bcrypt`) إلى `Argon2id` عند أول تسجيل دخول (`verify_and_upgrade`).
    - التوليد والتحقق من سيريال تفعيل العتاد عبر `HMAC-SHA256` ومقارنة الزمن الثابت (`subtle::ConstantTimeEq`).
    - توليد رموز الجلسات العشوائية الآمنة (`CSPRNG`) وحفظها مجزأة بـ `SHA-256` مع التحقق من أسرار الإنتاج (`assert_safe_production_config`).
  - **مخطط قاعدة بيانات PostgreSQL (`crates/cafe-db/migrations/0001_initial_schema.sql`):**
    - بناء كامل المخطط المكون من **27 جدولاً** مع إصلاح فجوات النسخة السابقة: إضافة `invoices.branch_id` و`invoices.updated_at`، وقيد `UNIQUE (branch_id, product_variant_id)` على `inventory`، والمفاتيح الأجنبية `tables.branch_id` (`UNIQUE (branch_id, number)`) و`orders.cashier_id`، وقيد `UNIQUE` على `currencies.code`، وفهرس جزئي `UNIQUE` على `users.username` للحسابات النشطة غير المحذوفة.
    - بناء البذور الافتراضية المتكررة بأمان (`seed_defaults`: 10 إعدادات، 4 عملات، `الفرع الرئيسي`، وحساب `admin` الافتراضي) ومستودعات المصادقة/الجلسات/سجل النشاط وتفعيل العتاد/الساعة الرتيبة.
  - **واجهة برمجة التطبيقات (`crates/cafe-api`):**
    - مسارات المصادقة: `POST /api/v1/auth/login` و`POST /api/v1/auth/logout` و`GET /api/v1/auth/me`.
    - مسارات تفعيل النظام: `GET /api/v1/system/activation` و`POST /api/v1/system/activation`.
    - حراس الصلاحيات وعزل الفروع والتحقق من التفعيل والساعة الرتيبة في `AuthenticatedUser` مع مسارات الفحص `/api/v1/owner/ping` و`/api/v1/branch/scope-check` ومحدد المعدل `LoginRateLimiter` (حظر لمدة دقيقة بعد 5 محاولات فاشلة).
    - ربط البذور والترحيل والتفعيل التطويري عند بدء التشغيل في `cafe-server` و`cafe-desktop`، وتحديث الواجهة التمهيدية `web/` إلى `v0.1.0-alpha.1`، وكتابة اختبارات التكامل `stage1_integration.rs` ضد PostgreSQL 16.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `46881026901`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`stage1_integration` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build` Run `46881032571` للوسم `v0.1.0-alpha.1`: نجح ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.1` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.1_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (الملف التنفيذي لتطبيق سطح المكتب)
    - `cafe-server.exe` (خادم الشبكة المحلية المستقل)
- **أين توقفنا:**
  - تم إغلاق المرحلة 1 بالكامل مع تزامن تام بين النسخة المحلية وGitHub (`v0.1.0-alpha.1`).
- **الخطوة القادمة (`v0.1.0-alpha.2`):**
  - بناء حزمة مكونات التصميم الصناعي المشتركة (`IIDS v1.0`) في `web/` وربط شاشات تسجيل الدخول وتفعيل النظام واختيار الفرع بمسارات API في Rust.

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
