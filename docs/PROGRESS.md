# سجل تقدم المشروع — Injezly Cafe Rust

## الحالة الحالية
- **الإصدار الحالي:** `v0.1.0-alpha.3` (Pre-release منشور على GitHub)
- **المستودع الخاص:** `https://github.com/ABDO-TECK/injezly-cafe-rust`
- **المسار المحلي المتزامن:** `c:\xampp\htdocs\injezly_cafe_rust`
- **المرحلة المكتملة:** المرحلة 3 — الشريحة الرأسية الأولى للكاشير (**Cashier POS**): قائمة الطعام والمتغيرات والمخزون والطلبات والفواتير المرتبطة بـ PostgreSQL
- **الخطوة القادمة:** المرحلة 4 (`v0.1.0-alpha.4`) — النادل وإدارة الطاولات والمطبخ اللحظي (**WebSockets KDS**)

---

## سجل المراحل

### المرحلة 3 (`v0.1.0-alpha.3`) — الشريحة الرأسية الأولى للكاشير والفواتير ✅
- **ما تم تنفيذه:**
  - **البذور التمهيدية للقائمة والطاولات (`crates/cafe-db/src/seed.rs`):**
    - بذر متكرر بأمان (`idempotent`) لـ 6 طاولات بالفرع الرئيسي، و4 فئات (`Coffee`, `Cold Drinks`, `Food`, `Desserts`)، و8 أصناف مع أحجام متعددة (`وسط`/`كبير`) ورصيد مخزون مبدئي `50` لكل متغير.
  - **مستودع نقطة البيع والفواتير (`crates/cafe-db/src/pos_repo.rs`):**
    - حساب الضرائب والخصومات ورسوم الخدمة على الخادم عبر `rust_decimal` (`calculate_invoice_totals`) دون الوثوق بحسابات العميل.
    - تسلسل رقم الطلب اليومي الآمن بالتزامن عبر `pg_advisory_xact_lock`.
    - قفل صفوف المخزون (`FOR UPDATE`) والخصم الفوري مع تسجيل حركة المخزون (`inventory_history`) واسترجاع الكميات تلقائياً عند إلغاء الطلبات.
    - الدفع المباشر (`direct_checkout`) أو سداد الطلبات المفتوحة (`pay_existing_order`) مع منع تكرار الدفع (`409 Conflict`) وتحرير الطاولات تلقائياً عند إغلاقها.
  - **مسارات HTTP API والواجهة التفاعلية (`crates/cafe-api/src/pos.rs` و`web/src/pages/CashierPosView.tsx`):**
    - مسارات: `GET /api/v1/pos/catalog`، `GET/POST /api/v1/pos/orders`، `POST /api/v1/pos/orders/{id}/pay`، `POST /api/v1/pos/orders/{id}/cancel`، `POST /api/v1/pos/checkout`، `GET /api/v1/pos/invoices`، `GET /api/v1/pos/invoices/{id}`، و`GET /api/v1/pos/shift-summary`.
    - شاشة الكاشير بتصميم **Industrial Pro** (البحث باختصار `F2`، فلاتر الفئات، بطاقات الأصناف والأحجام، السلة الجانبية، أنواع الطلب صالة/تيك أواي/توصيل، حوار الدفع متعدد الوسائل وحساب الباقي، إيصال الطباعة الحرارية/المتصفح `@media print`، وإدارة الطلبات المفتوحة وملخص الوردية)، مع اختبارات التكامل `stage3_pos_integration.rs`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `46984220434`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`14` اختبار وحدة وتكامل بما فيها `stage3_pos_integration` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build` Run `46984228388` للوسم `v0.1.0-alpha.3`: نجح ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.3` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.3_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (الملف التنفيذي لتطبيق سطح المكتب)
    - `cafe-server.exe` (خادم الشبكة المحلية المستقل)
- **أين توقفنا:**
  - تم إغلاق المرحلة 3 بالكامل مع تزامن تام بين النسخة المحلية وGitHub (`v0.1.0-alpha.3`).
- **الخطوة القادمة (`v0.1.0-alpha.4`):**
  - بناء شاشات النادل والطاولات والحجوزات وقناة البث اللحظي `WebSockets` لشاشة المطبخ (`KDS`) ومتابعة الحالات بالزمن الحقيقي.

### المرحلة 2 (`v0.1.0-alpha.2`) — مكونات IIDS الموحدة وبوابة الدخول والتفعيل ✅
- **ما تم تنفيذه:**
  - **إغناء سياق الفروع في الخلفية (`crates/cafe-db` و`crates/cafe-api`):**
    - تحديث استعلامات المصادقة والجلسات لجلب `branch_name` تلقائياً ضمن `AuthUser`.
    - إضافة `list_branches_for_user` ومسار `GET /api/v1/branches` المعزول حسب الدور (يرجع كل الفروع للمالك والفرع المعين فقط لباقي الأدوار)، وتوسيع اختبارات التكامل `stage1_integration.rs` لتغطيتها.
  - **حزمة المكونات الصناعية المشتركة (`web/src/components/iids/` و`web/src/styles/base.css`):**
    - تطبيق متغيرات وأنماط **Injezly Industrial Design System (IIDS v1.0)** بخصائص CSS منطقية كاملة للتبديل الفوري بين العربية (`RTL`) والإنجليزية (`LTR`)، بما يشمل: `AppShell` (شريط جانبي 76px + شريط علوي 72px مع مؤشر الاتصال والساعة الرتيبة ومبدّل الفرع للمالك)، `Icon` (الأيقونات الخطية الكاملة + `BrandMark`)، `Button`، `Input`، `Select`، `Badge`، `Surface`، `StatCard`، `Switch`، `Alert`، `Toast`، `Dialog`، و`DataTable` مع حالات التحميل والفراغ والخطأ.
  - **تطبيق الويب وسطحيّ التفعيل والدخول (`web/src/lib/` و`web/src/pages/`):**
    - عميل API (`api.ts`) يكتشف تشغيل **Tauri v2 WebView** (`http://127.0.0.1:8080`) أو المتصفح مع دعم تغيير عنوان خادم الشبكة المحلية، وآلة حالة المصادقة والتفعيل (`auth.tsx`).
    - بناء الشاشات المتصلة فعلياً بخادم Rust: `ConnectionStatusPage`، `ActivationPage` (نسخ بصمة المعالج والقرص وتفعيل السيريال)، `ClockTamperedPage`، `LoginPage` (مع إظهار/إخفاء كلمة المرور ومعالجة أخطاء `401/422/429`)، `RoleWorkspacePage`، ومعرض اختبار مكونات النظام `ComponentKitView`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `46973844066`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`13` اختبار وحدة وتكامل على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build` Run `46973850297` للوسم `v0.1.0-alpha.2`: نجح ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.2` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.2_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (الملف التنفيذي لتطبيق سطح المكتب)
    - `cafe-server.exe` (خادم الشبكة المحلية المستقل)
- **أين توقفنا:**
  - تم إغلاق المرحلة 2 بالكامل مع تزامن تام بين النسخة المحلية وGitHub (`v0.1.0-alpha.2`).
- **الخطوة القادمة (`v0.1.0-alpha.3`):**
  - تنفيذ الشريحة الرأسية الأولى للكاشير (POS): نماذج ومستودعات المنتجات والفئات والمتغيرات والطلبات والفواتير وحساب الضرائب والخصومات بـ `rust_decimal` وشاشة الكاشير التفاعلية.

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
