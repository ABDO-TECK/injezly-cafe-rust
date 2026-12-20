# سجل تقدم المشروع — Injezly Cafe Rust

## الحالة الحالية
- **الإصدار المنشور حالياً:** `v0.2.0-beta.30` (`Pre-release` منشور على GitHub عبر `Release Build` Run `50656257592` بمفتاح `Ed25519` الإنتاجي المخصص من `GitHub Secrets`)
- **المستودع العام:** `https://github.com/ABDO-TECK/injezly-cafe-rust`
- **المسار المحلي المتزامن:** `c:\xampp\htdocs\injezly_cafe_rust`
- **المرحلة الحالية:** المرحلة 32 (`v0.2.0-beta.30` — Issue `#24`) مكتملة ومنشورة — فرض وضع الإنتاج التلقائي وتوليد `CAFE_SECRET_KEY` عشوائي (64 حرفاً) في نسخ الإصدار من `InjezlyCafe.exe` وترقية ملفات `.env` القديمة، ترحيل أي سجل تفعيل تطويري قديم (`plan_code = 'legacy'` و`machine_code IS NULL`) تلقائياً إلى **التجربة المجانية 14 يوماً** مع تفعيل المراسي الثلاث والـ Watchdog، تضمين المفتاح العام الحقيقي **`INJEZLY_LICENSE_PUBLIC_KEY_HEX`** داخل البناء، وتوفير أداة المشغّل المستقلة `injezly-keygen.exe` عبر [build-keygen.yml](../.github/workflows/build-keygen.yml) (غير مشحونة للعملاء)
- **الخطوة القادمة:** اختبار `v0.2.0-beta.30` ميدانياً بالكامل (ترقية جهاز قديم ← تجربة 14 يوماً، حذف وإعادة تثبيت ← بقاء نفس الأيام المتبقية عبر مرساة `DPAPI`، إصدار مفتاح حقيقي من `injezly-keygen.exe` وتفعيله بصيغة `INJ2-...` وملف `.injzlic`، وتجربة كود فك قفل الوقت `CLK2-...`)

---

## سجل المراحل

### فرض وضع الإنتاج والترخيص في سطح المكتب، ترحيل سجلات `legacy` للتجربة 14 يوماً، وتضمين المفتاح العام الحقيقي (`v0.2.0-beta.30` · Issue `#24`) ✅
- **ما تم تنفيذه:**
  - **فرض وضع الإنتاج التلقائي في نسخ الإصدار من `InjezlyCafe.exe` (`crates/cafe-desktop/src/embedded_pg.rs`, `src/main.rs`, `installer/scripts/init-db.ps1`):**
    - إضافة `ensure_desktop_production_env` لترقية ملفات `.env` القديمة من `APP_ENV=development` إلى `APP_ENV=production` وتوليد `CAFE_SECRET_KEY` عشوائي (64 محرف Hex) تلقائياً وإزالة `ADMIN_DEFAULT_PASSWORD=admin123` غير الآمنة عند وجودها دون المساس بـ `DATABASE_URL`.
    - تحديث `write_managed_env_file` و`init-db.ps1` لكتابة `APP_ENV=production` مع مفتاح عشوائي منذ أول تثبيت، وإجبار `force_production = !cfg!(debug_assertions)` في `main.rs` لضمان عدم تشغيل `ensure_dev_activation` إطلاقاً في نسخ العملاء وتفعيل المراسي الثلاث والـ Watchdog دائماً.
  - **ترحيل الأجهزة القديمة المحدَّثة تلقائياً (`crates/cafe-db/src/system_repo.rs`):**
    - أي سجل قديم من التفعيل التطويري (`machine_code IS NULL` و`plan_code = 'legacy'`) يُعطَّل بسلاسة في وضع الإنتاج ويتحول الجهاز إلى **التجربة المجانية 14 يوماً** بدلاً من عرض «مدى الحياة» أو `hardware_mismatch`.
  - **أداة المشغّل المستقلة `injezly-keygen.exe` والمفتاح العام الإنتاجي (`build-keygen.yml`, `release.yml`, `GitHub Secrets`):**
    - إضافة [build-keygen.yml](../.github/workflows/build-keygen.yml) (يدوي `workflow_dispatch` فقط — لا يُرفع إلى Releases العامة)، وتحسين [cafe-keygen/src/main.rs](../crates/cafe-keygen/src/main.rs) لفتح المتصفح تلقائياً وحفظ المفاتيح في `secrets/` بجوار التنفيذي.
    - حفظ المفتاح العام الحقيقي في `GitHub Secrets` باسم `INJEZLY_LICENSE_PUBLIC_KEY_HEX` مع إضافة خطوة تحقق في `release.yml` تؤكد تضمينه (`Custom Ed25519 license public key configured (64 hex chars).`).
  - **الاختبارات (`stage25_hardware_trial_timed_license_and_clock_guard_integration.rs`):**
    - إضافة خطوة تمهيدية تحاكي وجود سجل `LEGACY-DEV-KEY` قديم والتحقق من تعطيله وتفعيل التجربة المجانية 14 يوماً تلقائياً.
- **نتائج الاختبارات والبناء على GitHub:**
  - `Build Operator Keygen (Windows x64)` Run `50654422517`: نجح (`2m8s`) وتم تنزيل `secrets/injezly-keygen.exe` (`1,735,680` بايت) محلياً.
  - `CI` Run `50655787171` (على Commit `f55f78c`): نجحت جميع الوظائف الثلاث من أول محاولة (`Frontend (React + TypeScript)` في `16s`، `Tauri v2 Desktop Check (Windows)` في `1m54s`، `Rust Workspace + PostgreSQL Tests` في `3m45s` شاملة `clippy -- -D warnings` و`stage1`–`stage25` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50656257592` للوسم `v0.2.0-beta.30`: نجح (`17m6s`) مع تأكيد تضمين المفتاح العام المخصص (`64 hex chars`) ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.30`:
    - `Injezly-Cafe-delta-0.2.0-beta.29-to-0.2.0-beta.30.injzpatch` (`3,858,021` بايت)
    - `Injezly-Cafe-0.2.0-beta.30-app-files.zip` (`18,351,816` بايت)
    - `Injezly-Cafe-0.2.0-beta.30-Windows-x64-Setup.exe` (`52,205,960` بايت)
    - `update-manifest.json` (`3,681` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#24` مغلقة بالإصدار `v0.2.0-beta.30`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### نظام الترخيص غير المتماثل `Ed25519`، ربط العتاد والبارتشن، التجربة المجانية (14 يوماً)، حراسة الساعة، واستوديو المفاتيح المستقل (`v0.2.0-beta.29` · Issue `#23`) ✅
- **ما تم تنفيذه:**
  - **بصمة العتاد والبارتشن، التوقيع الرقمي `Ed25519`، المراسي وحراسة الوقت (`crates/cafe-security/{hardware,license,anchors,clock,activation,lib}.rs`):**
    - قراءة معرّف المعالج الحقيقي (`CPUID` leaf `0x0000_0001` + تجزئة اسم المعالج على `x86_64`) وهوية كل من بارتشن التثبيت وبارتشن البيانات (`GetVolumeInformationW` + `GetVolumeNameForVolumeMountPointW` على Windows، و`MetadataExt::dev()` فقط على Unix لمطابقة دلالة البارتشن) وبناء `MC-XXXX-XXXX-XXXX-XXXX`.
    - اعتماد توقيع غير متماثل `Ed25519` (`verify_strict`) بدون أي مفتاح سري لتوليد التراخيص داخل برنامج العميل، ودعم `INJ2-...` وملفات `.injzlic` وأكواد فك قفل الوقت `CLK2-...` مع تمرير اختياري لـ `INJEZLY_LICENSE_PUBLIC_KEY_HEX` في `.github/workflows/release.yml`.
    - 3 مراسي مستقلة لمنع تصفير الفترة التجريبية أو إعادة استخدام المفاتيح: `PostgreSQL` + `Windows DPAPI Registry` (`HKCU\Software\InjezlyCafe\AnchorV2`) + ملف مخفي مشفّر `AES-256-GCM` (`<data_dir>/.lic_anchor`)، مع دالة `reset_external_anchors_clock` لتحديث المرساة عند تطبيق كود `CLK2-...` صالح.
    - حراسة ساعة من 3 طبقات (`5m` سماح رجوع للخلف، `±5m` انجراف حي مقابل `Instant`، `±15m` فحص شبكي `Cloudflare`/`Google`، و`14` يوماً حد أقصى للقفز للأمام دون إنترنت) دون تسميم `last_valid_time` عند رصد تلاعب.
  - **قاعدة البيانات والـ API وحارس الخلفية (`0011_time_licensing_and_anchors.sql`, `system_repo.rs`, `cafe-api/src/{error,lib,auth,realtime}.rs`, `cafe-desktop`, `cafe-server`):**
    - إضافة حقول الترخيص الزمني وربط العتاد وجدولي `used_license_keys` و`license_trial_state` (محفوظان عند `reset_database_full` واستعادة النسخ).
    - إضافة المسارات `POST /api/v1/system/clock/recheck` و`GET /api/v1/owner/license` و`POST /api/v1/owner/license/renew` وتحديث `GET/POST /api/v1/system/activation` مع إبقاء التوافق الخلفي لغير الإنتاج (`stage1`–`stage24`).
    - تشغيل `spawn_security_watchdog` كل 30 ثانية لمراقبة الانجراف الحي والعتاد والوقت الشبكي وبث `security_locked` / `license_updated` لحظياً عبر WebSocket.
  - **أداة المشغّل المستقلة (`crates/cafe-keygen` — `injezly-keygen`):**
    - واجهة ويب عربية محلية (`127.0.0.1:9090`) وأوامر CLI (`init-keys`, `issue`, `clock-unlock`, `serve`) مع سجل إصدار محلي؛ **غير مشحونة إطلاقاً** في مُثبّت العميل أو حزمة التحديثات، وكافة ملفات المفاتيح الخاصة مستبعدة في `.gitignore`.
  - **الواجهات الأمامية (`api.ts`, `auth.tsx`, `ActivationPage.tsx`, `ClockTamperedPage.tsx`, `OwnerWorkspaceView.tsx`, `RoleWorkspacePage.tsx`) والتوثيق (`docs/LICENSING.md`):**
    - عرض كود الجهاز مع زر النسخ وتفاصيل المعالج/البارتشنين وحالة الترخيص، واستيراد `.injzlic`، وشاشة قفل الوقت مع إعادة الفحص وكود `CLK2-...`، وتبويب **الترخيص والاشتراك** للمالك، وشريط تنبيه التجربة المجانية / قرب الانتهاء (`≤ 5` أيام).
  - **الاختبارات (`stage25_hardware_trial_timed_license_and_clock_guard_integration.rs`):**
    - التحقق الشامل من التجربة التلقائية 14 يوماً، مقاومة حذف `system_activations`، انتهاء الصلاحية، رفض HMAC القديم والمفاتيح المخصصة لجهاز آخر، منع إعادة الاستخدام (`409`)، التراكم عند التجديد المبكر بـ `.injzlic`، قفل تغيّر المعالج/البارتشن، طبقات حراسة الوقت الثلاث وفك القفل بـ `CLK2-...` لمرة واحدة، والحفاظ على التراخيص عند إعادة تهيئة القاعدة.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50649977394` (على Commit `37138b4`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `14s`، `Tauri v2 Desktop Check (Windows)` في `1m33s`، `Rust Workspace + PostgreSQL Tests` في `3m27s` شاملة `clippy -- -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage25` و`cafe-security` و`cafe-db` و`cafe-keygen` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50650416051` للوسم `v0.2.0-beta.29`: نجح (`17m43s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.29` (تم التحقق من عدم تضمين `cafe-keygen`):
    - `Injezly-Cafe-delta-0.2.0-beta.28-to-0.2.0-beta.29.injzpatch` (`6,428,693` بايت)
    - `Injezly-Cafe-0.2.0-beta.29-app-files.zip` (`18,367,686` بايت)
    - `Injezly-Cafe-0.2.0-beta.29-Windows-x64-Setup.exe` (`52,211,116` بايت)
    - `update-manifest.json` (`3,656` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#23` مغلقة بالإصدار `v0.2.0-beta.29`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### ضبط أدوار الكاشير والنادل والباريستا، وضع الطباعة فقط، إصلاح مصمم الفاتورة، النسخة الوحيدة من الـ Tray، إعادة تهيئة القاعدة، وتبويبات المالك (`v0.2.0-beta.28` · Issue `#22`) ✅
- **ما تم تنفيذه:**
  - **وضع `ticket_only` وتدفق العمل والصلاحيات بين الأدوار (`ops_repo.rs`, `pos_repo.rs`, `owner_repo.rs`, `pos.rs`, `ops.rs`, `printing.rs`, `KitchenDisplayView.tsx`, `OperationalSettingsSections.tsx`, `CashierPosView.tsx`, `WaiterFloorView.tsx`):**
    - إيقاف قائمة الباريستا (`list_kds_queue` / `list_recent_dismissed_kds`) وإخفاء عناصر التحكم بالكرت/الصوت في `ticket_only` مع عرض حالة واضحة بديلة في `KitchenDisplayView`.
    - إغلاق طلب التيك أواي مباشرةً كـ `completed` مع تعيين `barista_dismissed_at` وطباعة بون المطبخ تلقائياً عند وجود أصناف بار/مطبخ في وضع `ticket_only`.
    - فصل إعدادات سير عمل الباريستا حسب الفرع (`get_print_settings_for_branch` / `update_print_settings_for_branch`) مع إبقاء تصميم الفاتورة عاماً على النظام.
    - تقييد النادل (`Waiter`) بطلبات الصالة (`dine_in`) فقط في الـ API والواجهة، والسماح للكاشير بتحرير الطاولات المشغولة بدون طلبات نشطة (`POST /api/v1/floor/tables/{id}/status`).
    - إتاحة تعديل الطلب المكتمل والمدفوع خلال 30 دقيقة للكاشير **باعتماد مدير الفرع أو المالك** مع مزامنة الفاتورة وطباعة البون الكامل مميزاً للأصناف الجديدة (`[+ جديد]`).
    - توحيد إلغاء الطلب المدفوع/المكتمل والفاتورة المرتبطة به في معاملة واحدة **باعتماد مدير الفرع أو المالك** مع استرجاع المخزون وتحرير الطاولة (وإصلاح شرط `cancel_order` في `pos_repo.rs` ليسمح بإلغاء الطلبات `completed` فقط عند `allow_paid_cancel == true`).
    - إزالة المفتاح المكرر `show_kitchen_buttons` وربط `auto_print_kitchen_ticket` بوضع `barista_workflow_mode`.
  - **إصلاحات مصمم الفاتورة والعلامة المائية (`templates.rs`, `html_templates.rs`, `cafe-printer/src/lib.rs`, `ReceiptDesignerAdvancedControls.tsx`, `PrintersWorkspaceView.tsx`):**
    - تحديث الترتيب الافتراضي لـ `detail_blocks` ليطابق الصورة المرفقة بالضبط (`date`, `time`, `cashier`, `branch`, `order_type`, `table_or_waiter`, `customer_name`, `driver_name`, `customer_phone`, `customer_address`).
    - إضافة 8 خيارات تحكم في التذييل ورمز الـ QR وبون المطبخ (`show_footer_branch_address`, `show_footer_branch_phone`, `show_footer_message`, `custom_branch_address`, `custom_branch_phone`, `qr_label`, `show_kitchen_footer_note`, `kitchen_footer_note`)، وإزالة النص البديل الثابت عند مسح رسالة الشكر.
    - تحديث العلامة المائية الدائمة غير القابلة للتعديل إلى **`Powered by injezly.com`** فقط في كافة الفواتير وورقة الاختبار وتقارير الوردية (الحراري وA4).
  - **إصلاح النسخة الوحيدة عند التشغيل من الـ Tray (`crates/cafe-desktop/Cargo.toml`, `src/main.rs`):**
    - إضافة `tauri-plugin-single-instance = "2"` لإعادة إظهار وتركيز النافذة القائمة في الخلفية بدلاً من فتح نسخة ثانية.
  - **إعادة تهيئة قاعدة البيانات بالكامل للمالك فقط وتنظيم الإعدادات (`owner_repo.rs`, `owner.rs`, `api.ts`, `OwnerWorkspaceView.tsx`):**
    - إضافة المسار `POST /api/v1/owner/database/reset` بحماية كلمة مرور المالك + عبارة التأكيد (`RESET` أو `إعادة تهيئة`) + نسخة أمان تلقائية قبل التصفير (`injezly-safety-pre-reset`)، مع الحذف الآمن وفق ترتيب الـ FK (`DELETE FROM`) للاحتفاظ بتفعيل الترخيص والنسخ الاحتياطية وتقارير الأخطاء و`last_valid_time` وجلسة المالك النشطة.
    - إعادة تنظيم صفحة إعدادات المالك في 5 تبويبات فرعية (`عام وضرائب وعملات`, `التشغيل والباريستا`, `الوصول عن بُعد`, `النسخ وإعادة التهيئة`, `التشخيص والسجل`).
  - **الاختبارات (`stage24_workflow_modes_receipt_and_db_reset_integration.rs` وتحديث `stage4`/`stage8`/`stage10`/`stage11`/`stage13`/`stage14`/`stage16`/`stage22`/`stage23`):**
    - تغطية وضع `ticket_only`، تعديل الطلب المكتمل خلال 30 دقيقة، الإلغاء الموحّد للمدفوع والفاتورة، مصفوفة أدوار النادل/الكاشير، إعدادات سير العمل لكل فرع، مصمم الفاتورة والعلامة المائية `Powered by injezly.com`، وإعادة تهيئة قاعدة البيانات مع الحفاظ على الجلسة والتفعيل والنسخ وتقارير الأخطاء.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50572113182` (على Commit `35c5d83`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `14s`، `Tauri v2 Desktop Check (Windows)` في `1m28s`، `Rust Workspace + PostgreSQL Tests` في `5m3s` شاملة `clippy -- -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage24` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50572579126` للوسم `v0.2.0-beta.28`: نجح (`16m29s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.28`:
    - `Injezly-Cafe-delta-0.2.0-beta.27-to-0.2.0-beta.28.injzpatch` (`5,155,288` بايت)
    - `Injezly-Cafe-0.2.0-beta.28-app-files.zip` (`17,508,450` بايت)
    - `Injezly-Cafe-0.2.0-beta.28-Windows-x64-Setup.exe` (`51,899,229` بايت)
    - `update-manifest.json` (`3,596` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#22` مغلقة بالإصدار `v0.2.0-beta.28`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### توحيد الصالة والطاولات، التقارير المالية الشاملة، وتطوير مصمم الفاتورة (`v0.2.0-beta.27` · Issue `#21`) ✅
- **ما تم تنفيذه:**
  - **دمج أقسام الطاولات والصالة والحجوزات عند مدير الفرع (`RoleWorkspacePage.tsx`, `WaiterFloorView.tsx`, `BranchManagerView.tsx`):**
    - دمج عناصر القائمة الجانبية الثلاثة (`tables`, `floor`, `requests`) في مدخل واحد موحّد (`الصالة والطاولات والحجوزات`) مع 3 تبويبات داخلية (`إدارة الطاولات`، `صالة الطاولات المباشرة`، `الحجوزات وطلبات الطاولات`).
    - إضافة الخاصية `embedded?: boolean` إلى `WaiterFloorView` لتضمين الصالة والحجوزات داخل لوحة مدير الفرع بشريط أدوات مدمج بدون ترويسات مكررة، مع بقاء شاشة النادل مستقلة كما هي.
  - **التقارير المالية الشاملة للمالك ومدير الفرع وتصدير CSV (`owner_repo.rs`, `owner.rs`, `api.ts`, `FinancialReportView.tsx`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`):**
    - توسيع `FinancialReport` وإضافة `OrderTypeReportRow`, `ShiftPeriodRow`, `ShiftsPeriodSummary`, `DriverReportRow`, `ModifierReportRow`, `InventoryFinancialSummary`, `BranchFinancialRow` مع الحفاظ على التوافق التام مع الحقول السابقة.
    - احتساب تكلفة البضاعة المباعة الفعلية (وصفات الخام مع تحويل الوحدات عبر `convert_unit_quantity` + التكلفة المباشرة للصنف/الحجم/المخزون + تكلفة خام الإضافات + التكاليف اليدوية)، تكلفة الهالك والتوريد، صافي الربح والهامش بعد الهالك، الملغي وغير المحصّل، التفصيل اليومي للأرباح والخسائر، أنواع الطلبات، الورديات وفروق الخزينة، الطيارون (`COD`)، قيمة المخزون الحالي والتنبيهات، ومقارنة ربحية الفروع.
    - توسيع تصدير `CSV` ليشمل كافة الملخصات والجداول الجديدة، وبناء المكوّن المشترك `FinancialReportView.tsx` (أزرار فترات سريعة، 8 بطاقات مؤشرات، و4 تبويبات منظّمة) واستخدامه في لوحتَي المالك ومدير الفرع.
  - **إعادة تطوير مصمم الفاتورة والعلامة المائية الثابتة (`templates.rs`, `html_templates.rs`, `cafe-printer/src/lib.rs`, `cafe-api/src/lib.rs`, `api.ts`, `ReceiptDesignerAdvancedControls.tsx`, `PrintersWorkspaceView.tsx`):**
    - استبدال رقم الهاتف الثابت (`phone: 01096352154`) بعلامة مائية دائمة غير قابلة للتعديل أو الحذف تحمل `injezly.com` في فواتير العملاء وورقة الاختبار وتقارير الوردية (الحراري وA4).
    - إضافة مكتبة خطوط عربية مدمجة (10 خيارات)، ورفع حتى 6 خطوط خارجية (`.ttf`/`.otf`/`.woff`/`.woff2`) تُحقن محلياً عبر `@font-face` مع تحقق أمني صارم ضد حقن CSS ورفع حد الطلب لـ `16MB` على `/printers/settings` و`/printers/preview-layout`.
    - إضافة تحكم مستقل في الخط والحجم (`%`) والوزن لكل قسم من أقسام الفاتورة الـ 8، وفصل جدول الأصناف (`.items-table`) عن جدول الإجماليات (`.totals-table`) مع `<colgroup>` نسبية ديناميكية وجدول بون المطبخ (`.kitchen-table`).
    - ضبط كثافة افتراضية متماسكة وإزالة الفراغات الزائدة مع إضافة أنماط كثافة عامة وتحكم مستقل لكل جدول (العرض `%`، الحشو الرأسي والأفقي، الهوامش، نمط الحدود: كامل/أفقي/متقطع/بدون، وتوزيع عرض الأعمدة).
    - تنظيم تبويب التصميم داخل `PrintersWorkspaceView.tsx` في 4 تبويبات واضحة (`الهوية والعناصر`, `الخطوط والنصوص`, `الجداول والأحجام`, `التلقائي والباريستا`) مع `normalizePrintTemplate` لضمان التوافق التام مع القوالب المحفوظة مسبقاً.
  - **الاختبارات (`stage23_financial_reports_and_receipt_designer_integration.rs`):**
    - اختبار تكلفة الوصفات والإضافات والهالك، صافي الربح بعد الهالك، الورديات، الملغي، تقارير المالك ومدير الفرع، تصدير `CSV`، حفظ واسترجاع الخطوط الخارجية وإعدادات الجداول، التحقق من `@font-face` و`items-table`/`totals-table`/`<colgroup>`، ووجود `injezly.com` وعدم وجود `01096352154` (وتحديث `stage13` للتحقق من العلامة المائية الجديدة).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50438643731` (على Commit `6fc7d36`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `17s`، `Tauri v2 Desktop Check (Windows)` في `2m28s`، `Rust Workspace + PostgreSQL Tests` في `3m58s` شاملة `clippy -- -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage23` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50439045282` للوسم `v0.2.0-beta.27`: نجح (`16m22s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.27`:
    - `Injezly-Cafe-delta-0.2.0-beta.26-to-0.2.0-beta.27.injzpatch` (`4,707,583` بايت)
    - `Injezly-Cafe-0.2.0-beta.27-app-files.zip` (`17,371,804` بايت)
    - `Injezly-Cafe-0.2.0-beta.27-Windows-x64-Setup.exe` (`51,818,282` بايت)
    - `update-manifest.json` (`3,589` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#21` مغلقة بالإصدار `v0.2.0-beta.27`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### حجوزات الكاشير، تمييز إضافات الباريستا، تعديل التيك أواي، إصلاح استعادة النسخ الاحتياطي، نظام تقارير الأعطال، والتعريب الكامل (`v0.2.0-beta.26` · Issue `#20`) ✅
- **ما تم تنفيذه:**
  - **إصلاح جذري لاستعادة النسخ الاحتياطي (`crates/cafe-db/src/owner_repo.rs`, `crates/cafe-api/src/owner.rs`):**
    - معالجة خطأ `42703: column "id" does not exist` عبر فحص وجود عمود `id` في `information_schema.columns` داخل `reset_table_id_sequence` قبل تحديث التسلسل (خاصةً لجدولَي `product_modifier_groups` و`category_modifier_groups`).
    - إضافة تقاطع الأعمدة الآمن (`get_table_columns` و`safe_insert_jsonb_table`) لضمان استعادة النسخ القديمة دون فشل عند إضافة أعمدة جديدة ذات قيم افتراضية.
    - تنظيف وإعادة ربط المفاتيح المرجعية (`shift_id`, `waiter_id`, `cashier_id`, `table_id`, `material_id`, `modifier_option_id`, `printer_id`, `created_by`, `updated_by`) للقطات `v1` أو الجزئية، وإضافة سياق خطأ عربي دقيق لكل جدول مع تسجيل فشل الاستعادة تلقائياً في سجل الأعطال.
  - **نظام تسجيل الأعطال والتشخيص الشامل (`0010_system_error_reports.sql`, `diagnostics_repo.rs`, `error.rs`, `diagnostics.rs`, `lib.rs`, `diagnostics.ts`, `ErrorBoundary.tsx`, `ErrorReportsSettingsSection.tsx`, `App.tsx`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`):**
    - إنشاء جدول `system_error_reports` (محفوظ ولا يُمسح عند الاستعادة) مع نسخة احتياطية نصية محلية (`error-reports.jsonl`) بحد تدوير `2MB`.
    - إضافة الوسيط `capture_server_errors_middleware` لالتقاط أخطاء الخادم `>= 500` بالتفاصيل التقنية من `TechnicalErrorDetail` دون حلقات لا نهائية.
    - إضافة مسارات `/api/v1/diagnostics/reports` و`/{id}/resolve` و`/clear-resolved` و`/bundle` (تنزيل تقرير تشخيص كامل `JSON`).
    - تغليف التطبيق بـ `ErrorBoundary` ومراقبة أخطاء `window.onerror` / `unhandledrejection` وإضافة قسم إدارة الأعطال والتقارير داخل إعدادات المالك ومدير الفرع مع أزرار الإبلاغ اليدوي، نسخ ملخص الدعم، وتنزيل ملف التشخيص.
  - **تعديل طلبات التيك أواي وتمييز إضافات الباريستا (`pos_repo.rs`, `ops_repo.rs`, `KitchenDisplayView.tsx`, `CashierPosView.tsx`, `ops.css`, `pos.css`):**
    - تحديث `edit_existing_order` لمقارنة الأصناف القديمة المحضّرة (`ready`/`delivered`/`completed`) بالجديدة وتقسيم الكميات المضافة لصفوف `pending` مع إبقاء الكميات السابقة `ready`، وتفعيل `needs_kitchen_attention = TRUE` لإعادة عرض الطلب في شاشة الباريستا مميزاً بوضوح (`.is-modified`، شارة `+ جديد` للأصناف الجديدة، وشطب وشارة `تم تحضيره` للأصناف القديمة) وإعادة تشغيل صوت التنبيه، مع تصفير العلم عند الإنهاء/الإخفاء.
    - إتاحة تعديل طلبات التيك أواي غير المدفوعة والمدفوعة أثناء وجودها قيد التحضير في المطبخ، ومزامنة الفاتورة المرتبطة وبنودها (`invoices`, `invoice_items`) تلقائياً مع عرض فرق المبلغ المطلوب تحصيله أو رده.
    - تطوير زر حذف الصنف في سلة الكاشير إلى أيقونة سلة مهملات واضحة (`.pos-remove-btn`).
  - **حجز الطاولات من شاشة الكاشير (`ops.rs`, `CashierReservationsPanel.tsx`, `RoleWorkspacePage.tsx`, `CashierPosView.tsx`):**
    - إضافة `ensure_reservation_writer` للسماح للكاشير والنادل بإدارة الحجوزات الفردية والمدمجة وتحديث حالتها (مع إبقاء شرط `allow_waiter_reservations` للنادل فقط).
    - إنشاء لوحة `CashierReservationsPanel.tsx` متزامنة لحظياً مع النادل وتضمينها في قائمة الكاشير وربطها بزر سريع داخل منتقي الطاولات.
  - **التعريب الكامل (`PrintersWorkspaceView.tsx`, `InventoryWorkspacePanel.tsx`, `BranchManagerView.tsx`, `OwnerWorkspaceView.tsx`, `CashierPosView.tsx`, `ProfileWorkspaceView.tsx`, `ConnectionStatusPage.tsx`, `LoginPage.tsx`, `ActivationPage.tsx`, `ClockTamperedPage.tsx`, `AppShell.tsx`, `RemoteAccessSettingsSection.tsx`, `UpdatesWorkspaceView.tsx`):**
    - ترجمة حالات الطاولات وأنواع وحالات حركات المخزون ومهام وحالات الطباعة والإجراءات، وتعريب اسم العلامة التجارية (`إنجزلي. كافيه`) وتنظيف جميع المصطلحات الإنجليزية المتبقية في الوضع العربي (`WS`, `PDF`, `A4`, `COD`, `CSV`, `QR`, `LAN`, `USB`, `IP`, `Stage/Listener/Bridge`).
  - **اختبارات التكامل (`stage22_reservations_kds_diff_takeaway_backup_diagnostics_integration.rs`):**
    - التحقق من حجوزات الكاشير، تمييز الأصناف الجديدة والمحضّرة مسبقاً في الباريستا، تعديل تيك أواي مدفوع ومزامنة فاتورته، استعادة `v2` متضمنة `product_modifier_groups` واستعادة `v1` ذات `shift_id` غير موجود، ومسارات تقارير الأعطال وتنزيل ملف التشخيص.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50431008200` (على Commit `5a622c3`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `24s`، `Tauri v2 Desktop Check (Windows)` في `2m32s`، `Rust Workspace + PostgreSQL Tests` في `4m9s` شاملة `clippy -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage22` بما فيها `stage22_reservations_kds_diff_takeaway_backup_diagnostics` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50431488221` للوسم `v0.2.0-beta.26`: نجح (`10m56s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.26`:
    - `Injezly-Cafe-delta-0.2.0-beta.25-to-0.2.0-beta.26.injzpatch` (`5,068,591` بايت)
    - `Injezly-Cafe-0.2.0-beta.26-app-files.zip` (`17,037,138` بايت)
    - `Injezly-Cafe-0.2.0-beta.26-Windows-x64-Setup.exe` (`51,706,148` بايت)
    - `update-manifest.json` (`3,611` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#20` مغلقة بالإصدار `v0.2.0-beta.26`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### التجاوب الكامل مع الهواتف، تطوير شاشة الباريستا، منتقي الطاولات، الأصناف غير المتاحة، النسخ الاحتياطي الكامل، والتعريب (`v0.2.0-beta.25` · Issue `#19`) ✅
- **ما تم تنفيذه:**
  - **تجاوب حقيقي مع شاشات الهواتف (`web/index.html`, `AppShell.tsx`, `Icon.tsx`, `base.css`, `owner.css`, `manager.css`, `ops.css`, `pos.css`, `CashierPosView.tsx`, `RemoteAccessSettingsSection.tsx`):**
    - منع التمدد الأفقي (`overflow-x: clip`) وإضافة `viewport-fit=cover`، وزر قائمة جانبية منزلقة (`ids-mobile-drawer`) مع شريط تنقل سفلي مخصص للهاتف (`ids-mobile-bottom-nav`)، وشبكات إحصاءات ثنائية العمود وتخطيط نماذج عمود واحد للهاتف (`.mgr-form-2`، `.own-qr-layout`).
    - إضافة مبدّل `قائمة الأصناف / السلة` على الهواتف داخل شاشة الكاشير (`pos-mobile-tabs` و`is-mobile-catalog` / `is-mobile-cart`).
  - **إعادة تنظيم شاشة الباريستا (`KDS`) وإصلاح السهم العربي (`KitchenDisplayView.tsx`, `owner_repo.rs`, `ops.css`):**
    - إزالة الترويسة الثقيلة والتنبيهات وبطاقات الإحصاء الأربع لتعظيم عدد الطلبات الظاهرة على الشاشة عبر شريط أدوات مدمج (`.ops-kds-toolbar`).
    - إضافة إعدادات تخطيط الشاشة للمالك ومدير الفرع (`barista_grid_columns` تلقائي أو 2–6، `barista_card_density`: مضغوط/متوازن/مريح، `barista_max_rows` تلقائي أو 1–3 بدون تمرير) مع احتساب تلقائي حسب أبعاد الشاشة وتوريث وتجاوز على مستوى الفرع.
    - إصلاح اتجاه سهم الإضافات/الملاحظات في العربية (`↲` بدلاً من `↳` عند `lang === 'ar'`).
  - **مراجعة وتوحيد إعدادات الكاشير والنادل والباريستا (`OperationalSettingsSections.tsx`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`, `ops.rs`, `WaiterFloorView.tsx`):**
    - توحيد عناصر التحكم التشغيلية للكاشير والمخزون والباريستا والنادل (`allow_waiter_table_requests`, `allow_waiter_reservations`, `show_kitchen_buttons`, `barista_workflow_mode`, `auto_print_*`, مفاتيح الـ bump و`barista_auto_clear_minutes`) في لوحتَي المالك ومدير الفرع.
    - فرض `allow_waiter_table_requests` و`allow_waiter_reservations` برمجياً في الخادم (`403 Forbidden` عند التعطيل) وواجهياً في `WaiterFloorView.tsx`.
  - **منتقي الطاولات البصري في الكاشير (`CashierPosView.tsx`, `pos.css`):**
    - استبدال القائمة المنسدلة `pos-table-select` بزر يوضح الطاولة المختارة ويفتح نافذة اختيار بصرية (`Dialog size="lg"`) تدعم البحث برقم الطاولة أو المنطقة أو السعة والتصفية حسب الحالة والموقع مع خيار مسح التحديد.
  - **خيار عرض الأصناف غير المتاحة مشطوبة في الكاشير والنادل (`owner_repo.rs`, `pos_repo.rs`, `CashierPosView.tsx`, `WaiterOrderEditorView.tsx`, `pos.css`, `ops.css`):**
    - إضافة إعداد `show_unavailable_products_in_pos` للمالك ومدير الفرع؛ عند التفعيل تُرجَع الأصناف المعطّلة في `/api/v1/pos/catalog` مع `is_available = false` وتُعرض باهتة ومشطوبة بشارة `غير متاح` وغير قابلة للنقر، مع استمرار رفض طلبها من الخادم (`422 Unprocessable Entity`).
  - **ترقية النسخ الاحتياطي والاستعادة الكاملة (`owner_repo.rs`, `owner.rs`, `lib.rs`, `api.ts`, `OwnerWorkspaceView.tsx`):**
    - ترقية صيغة اللقطة إلى `injezly-cafe-backup-v2` لتغطي جميع جداول العمل والإعدادات الـ 38 (باستثناء `last_valid_time`) مع دعم استعادة النسخ القديمة `v1`.
    - إضافة `restore_logical_snapshot_json` بشكل معاملاتي يحافظ على `system_activations` و`backup_records` و`last_valid_time` وجلسة المالك النشطة، مع إنشاء نسخة أمان تلقائية (`injezly-safety-pre-restore-...`) قبل أي استعادة.
    - إضافة مسارَي `POST /api/v1/owner/backups/{id}/restore` و`POST /api/v1/owner/backups/restore-upload` (`64MB` حد أقصى)، وإبراز أزرار `إنشاء نسخة احتياطية` و`استعادة من ملف` وزر `استعادة` لكل صف داخل قسم النسخ الاحتياطي.
  - **التعريب الكامل وإزالة التنبيهات غير الضرورية (`RemoteAccessSettingsSection.tsx`, `RoleWorkspacePage.tsx`, `InventoryWorkspacePanel.tsx`, `CatalogManagerPanel.tsx`, `ModifiersManagerSection.tsx`, `UpdatesWorkspaceView.tsx`, `ActivationPage.tsx`, `CashierPosView.tsx`, `WaiterFloorView.tsx`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`, `crates/cafe-desktop/src/main.rs`):**
    - إزالة المسميات الإنجليزية الدخيلة داخل الواجهة العربية (بما فيها خيارات شريط النظام في سطح المكتب وحالات الطاولات والحجوزات والطلبات ورموز `CSV`/`COD`/`SKU`/`VPN`/`Add-ons`/`Auto`/`WYSIWYG` وغيرها)، وتصحيح الأسهم الاتجاهية في العربية (`←`).
    - حذف صناديق الملاحظات التوضيحية الزائدة وملاحظة نقل إعدادات الطباعة مع الإبقاء على الأخطاء والتحذيرات الفعلية والحالات الفارغة ونوافذ التأكيد.
  - **اختبارات التكامل (`stage21_kds_pos_settings_and_backup_restore_integration.rs`):**
    - تغطية توارث وتجاوز إعدادات تخطيط الباريستا، إظهار/إخفاء الأصناف غير المتاحة ورفض طلبها (`422`)، صلاحيات النادل (`403`)، وإنشاء واستعادة نسخة احتياطية كاملة `v2` (من السجل المحفوظ ومن ملف مرفوع) مع بقاء جلسة المالك صالحة وعودة الإعدادات بدقة.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50419762894` (على Commit `5f84dd9`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `15s`، `Tauri v2 Desktop Check (Windows)` في `2m16s`، `Rust Workspace + PostgreSQL Tests` في `3m38s` شاملة `clippy -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage21` بما فيها `stage21_kds_pos_settings_and_backup_restore_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50420292389` للوسم `v0.2.0-beta.25`: نجح (`12m47s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.25`:
    - `Injezly-Cafe-delta-0.2.0-beta.24-to-0.2.0-beta.25.injzpatch` (`3,345,868` بايت)
    - `Injezly-Cafe-0.2.0-beta.25-app-files.zip` (`16,752,777` بايت)
    - `Injezly-Cafe-0.2.0-beta.25-Windows-x64-Setup.exe` (`51,573,754` بايت)
    - `update-manifest.json` (`3,627` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#19` مغلقة بالإصدار `v0.2.0-beta.25`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### الوصول والمتابعة عن بُعد عبر Tailscale/VPN للمالك ومدير الفرع وإدارة الجلسات النشطة (`v0.2.0-beta.24` · Issue `#18`) ✅
- **ما تم تنفيذه:**
  - **محرك تصنيف الشبكة والفحص التلقائي لـ `Tailscale` وتوليد رمز `QR` (`crates/cafe-api/src/remote_access.rs`):**
    - إضافة محلل ومصنّف عناوين الشبكة (`IpCidr`, `parse_cidr_list`, `classify_client_ip`) لتمييز الاتصالات المحلية (`LAN` / `loopback`) عن شبكات `Tailscale` (`100.64.0.0/10` و`fd7a:115c:a1e0::/48`) ونطاقات `VPN` المخصصة (مثل `ZeroTier`) مع أولوية الفحص قبل `RFC1918` ومنع بادئة `/0`.
    - إضافة استخراج آمن لعنوان العميل الفعلي (`extract_client_ip`) يمنع تزوير `X-Forwarded-For` على الاتصالات المباشرة، مع ذاكرة تخزين مؤقت للسياسة (`CachedRemotePolicy`) لمدة ثانيتين تتحدث فورياً عند الحفظ.
    - إضافة فاحص `Tailscale` التلقائي (`probe_tailscale_status`) بدون نوافذ أوامر منبثقة (`CREATE_NO_WINDOW`) مع استخراج الروابط وتوليد رمز `QR` بصيغة `SVG`.
  - **إعدادات الوصول عن بُعد وإدارة الجلسات في قاعدة البيانات والـ API (`auth_repo.rs`, `owner_repo.rs`, `auth.rs`, `realtime.rs`, `owner.rs`):**
    - إضافة `RemoteAccessSettingsPayload` في `system_settings` (`remote_access_enabled` مغلق افتراضياً، `remote_allow_branch_manager`، `remote_read_only`، `remote_custom_cidrs`) و`OwnerOverview.remote_access_enabled`.
    - تطبيق التحقق عبر `ClientIp` و`AuthenticatedUser` و`WsAppAuth` / `execute_ws_rpc_with_ip` (بما يمنع التعديل عبر `HTTP` و`WebSocket JSON-RPC` عند تفعيل وضع القراءة فقط عن بُعد، ويسجل محاولات الدخول البعيد المرفوضة في `activity_log`، ويفعّل `; Secure` ديناميكياً لـ `X-Forwarded-Proto: https`).
    - إضافة مسارات المالك `/api/v1/owner/remote-access` و`/api/v1/owner/sessions/{id}/revoke` و`/api/v1/owner/sessions/revoke-remote` وإرجاع `access_mode` و`remote_read_only` في `/api/v1/auth/me`.
  - **تحصين CORS وتحسين أداء الاتصال البعيد (`lib.rs`, `Cargo.toml`, `cafe-desktop/src/main.rs`, `cafe-server/src/main.rs`):**
    - استبدال `AllowOrigin::mirror_request()` بدالة `is_allowed_cors_origin` المقيدة بالشبكة المحلية ونطاقات `Tailscale`/`Tauri`/`localhost`.
    - تفعيل `CompressionLayer` (`Gzip`) وإضافة `Cache-Control: public, max-age=31536000, immutable` لأصول `/assets`، وتشغيل `into_make_service_with_connect_info::<SocketAddr>()` في الخادمين.
  - **واجهة المالك وشريط الوضع البعيد (`RemoteAccessSettingsSection.tsx`, `OwnerWorkspaceView.tsx`, `RoleWorkspacePage.tsx`, `api.ts`, `auth.tsx`):**
    - بطاقة حالة `Tailscale` مع خطوات الإعداد العربية المبسطة والرابط المباشر ورمز `QR`، وضوابط السياسة والصلاحيات، وجدول الجلسات النشطة مع إنهاء أي جلسة أو جميع الجلسات البعيدة، وشريط إعلام عند الاتصال عن بُعد.
  - **اختبارات التكامل (`stage20_remote_access_and_sessions_integration.rs`):**
    - التحقق من حظر الدخول عن بُعد عند التعطيل، السماح للمالك ثم مدير الفرع مع حظر الكاشير عن بُعد، حظر التعديلات عبر `HTTP` و`WebSocket RPC` في وضع القراءة فقط، نطاق `ZeroTier` المخصص، إنهاء الجلسات البعيدة، ومنع تزوير `X-Forwarded-For`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50202774867` (على Commit `d9fc0b7`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `18s`، `Tauri v2 Desktop Check (Windows)` في `1m24s`، `Rust Workspace + PostgreSQL Tests` في `3m39s` شاملة `clippy -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage20` بما فيها `stage20_remote_access_and_sessions_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50203337371` للوسم `v0.2.0-beta.24`: نجح (`12m47s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.24`:
    - `Injezly-Cafe-delta-0.2.0-beta.23-to-0.2.0-beta.24.injzpatch` (`4,200,451` بايت)
    - `Injezly-Cafe-0.2.0-beta.24-app-files.zip` (`16,648,128` بايت)
    - `Injezly-Cafe-0.2.0-beta.24-Windows-x64-Setup.exe` (`51,521,047` بايت)
    - `update-manifest.json` (`3,526` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#18` مغلقة بالإصدار `v0.2.0-beta.24`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### ترقية لوحتَي المالك ومدير الفرع، نغمات الباريستا المخصصة، الفتح بحجم الشاشة، ونظام Tray (`v0.2.0-beta.23` · Issue `#17`) ✅
- **ما تم تنفيذه:**
  - **مراجعة وترقية لوحة المالك ومدير الفرع ودقة حسابات المخزون (`crates/cafe-db/src/owner_repo.rs`, `crates/cafe-db/src/manager_repo.rs`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`):**
    - إصلاح حسابات تنبيهات النقص والنفاد في `get_owner_overview` و`get_branch_overview` و`OwnerBranchDetails` باستخدام `list_branch_inventory` (بما يشمل `available_servings` للوصفات والأصناف ذات المخزون المشترك ووضع عدم تتبع المخزون `inventory_enabled = false`) وإدراج المواد الخام (`list_materials_with_stock`) بشكل منفصل ومنضبط.
    - إضافة الورديات المفتوحة المباشرة (`active_shifts`)، وتوزيع مبيعات اليوم حسب طريقة الدفع (`payment_breakdown_today`)، ومبالغ الدفع عند الاستلام غير المحصلة (`unpaid_cod_total` / `unpaid_cod_orders`)، وطلبات الملغاة، والسائقين النشطين، ومجموعات الإضافات، وشارات سياسات الفرع، مع جدول المراقبة السريعة (`critical_stock_watch` / `low_stock_items` / `low_stock_materials` بحساب `يكفي لـ X بيعة`) وتحديث لوحة تفاصيل الفروع والتعريب الكامل.
  - **ترقية صوت إشعار الباريستا (`KDS`) وإتاحة رفع صوت مخصص (`owner_repo.rs`, `ops_repo.rs`, `ops.rs`, `printing.rs`, `lib.rs`, `web/src/lib/baristaSound.ts`, `BaristaSoundSettingsSection.tsx`, `KitchenDisplayView.tsx`, `web/src/lib/api.ts`):**
    - استبدال نغمة التنبيه الحادة القديمة بأربع نغمات ضيافة لطيفة عبر Web Audio API (`chime` افتراضياً، `bell`، `soft`، `urgent`) بالإضافة إلى خيار `'custom'` لرفع ملف صوتي خاص (`.mp3`, `.wav`, `.ogg`, `.m4a`, `.aac`, `.webm`, `.flac` بحد أقصى 1.5 ميجابايت مع التحقق من نوع MIME وتوسيع حد الطلب إلى `4MB`).
    - إتاحة الإعداد وزر المعاينة في إعدادات المالك (افتراضي الشبكة) وإعدادات مدير الفرع (تخصيص على مستوى الفرع) واسترجاعه عبر `/api/v1/ops/workflow-settings` مع عزل سياق المالك عن الفرع المعيّن عند عدم تمرير `branch_id`.
  - **التكبير التلقائي عند الفتح والعمل في شريط النظام (`crates/cafe-desktop/Cargo.toml`, `tauri.conf.json`, `crates/cafe-desktop/src/main.rs`):**
    - ضبط `"maximized": true` وتكبير النافذة الرئيسية عند البدء مع دعم التبديل إلى ملء الشاشة (`Full Screen`).
    - تفعيل ميزة `tray-icon` في `Tauri v2`: إخفاء النافذة عند الإغلاق مع بقاء الخادم و`PostgreSQL` قيد العمل في الخلفية، واستعادة النافذة والتركيز عليها بالضغط كلك شمال على الأيقونة، وتوفير قائمة كلك يمين (`فتح النظام`، `تبديل ملء الشاشة`، `فتح في المتصفح (Localhost)`، `إخفاء إلى شريط المهام`، `إغلاق النظام نهائياً` الذي ينفذ إيقافاً نظيفاً للخادم وقاعدة البيانات).
  - **اختبارات التكامل (`stage19_dashboards_and_barista_sound_integration.rs`):**
    - تغطية دقة عدادات المخزون للمالك ومدير الفرع مع الوصفات والأكواب المشتركة والمواد الخام وتعطيل المخزون، وتغطية إحصائيات التوصيل/الورديات/الدفع، وتوارث الصوت المخصص للباريستا وتجاوز الفرع ورفض الصيغ غير الصوتية (`422`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `50185636666` (على Commit `18167e7`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `12s`، `Tauri v2 Desktop Check (Windows)` في `1m38s`، `Rust Workspace + PostgreSQL Tests` في `3m51s` شاملة `clippy -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage19` بما فيها `stage19_dashboards_and_barista_sound_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `50186298795` للوسم `v0.2.0-beta.23`: نجح (`15m22s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.23`:
    - `Injezly-Cafe-delta-0.2.0-beta.22-to-0.2.0-beta.23.injzpatch` (`4,207,540` بايت)
    - `Injezly-Cafe-0.2.0-beta.23-app-files.zip` (`16,372,684` بايت)
    - `Injezly-Cafe-0.2.0-beta.23-Windows-x64-Setup.exe` (`51,416,965` بايت)
    - `update-manifest.json` (`3,551` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#17` مغلقة بالإصدار `v0.2.0-beta.23`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### المستلزمات المشتركة، هامش تسامح الساعة بعد الخمول، وإعادة مزامنة الكاشير عند الاستيقاظ (`v0.2.0-beta.22` · Issue `#16`) ✅
- **ما تم تنفيذه:**
  - **أداة الربط الجماعي للمادة الخام بعدة أصناف وإرشادات المخزون (`manager_repo.rs`, `owner.rs`, `manager.rs`, `crates/cafe-api/src/lib.rs`, `web/src/lib/api.ts`, `InventoryWorkspacePanel.tsx`, `CatalogManagerPanel.tsx`):**
    - إضافة `bulk_link_material_to_variants` مع مسارَي `/api/v1/owner/materials/{id}/link-variants` و`/api/v1/manager/materials/{id}/link-variants` للربط/التحديث أو فك الربط مع التحقق من وحدة القياس وعزل الفروع وتمكين تتبع الأصناف غير المتتبعة عند تغطية كل أحجامها.
    - إضافة نافذة `ربط «المادة» بعدة أصناف` في لوحة المواد الخام مع التصفية حسب الفئة والبحث وتنبيهات التحويل من `رصيد مباشر` إلى وصفة أو العكس، بالإضافة إلى إرشادات واضحة في نموذج المنتج وتبويب المواد الخام لتمييز المستلزمات المشتركة (مثل الأكواب الورقية).
  - **إصلاح إنذار تلاعب ساعة النظام الكاذب بعد الخمول (`crates/cafe-db/src/system_repo.rs`):**
    - إضافة الثابت `CLOCK_ROLLBACK_TOLERANCE_SECS = 300` داخل `validate_and_update_monotonic_clock` لامتصاص السباق بين الطلبات المتزامنة وتعديلات `NTP` البسيطة بعد النوم/الاستيقاظ، مع جعل جملة التحديث لا تخفض قيمة `last_valid_time` المخزنة أبداً.
  - **إعادة المزامنة عند العودة من الخلفية وحماية الكاشير (`web/src/lib/realtime.ts`, `web/src/pages/CashierPosView.tsx`):**
    - إطلاق حدث المزامنة (`ws_reconnected`) عند العودة للنشاط بعد إخفاء أو فقدان تركيز مطول أو فجوة سكون مؤقت (`sleep watchdog`) أو استعادة الشبكة، حتى لو ظلت قناة `WebSocket` مفتوحة.
    - حماية استدعاءات الكاشير (`loadCatalog`, `loadOrdersAndInvoices`, `loadShiftSummary`) بعدادات تسلسل الطلبات لمنع الاستجابات القديمة المتأخرة، وإغلاق نافذة التحصيل أو تحرير الطلب تلقائياً إذا تبيّن سداد الطلب أو إلغاؤه مع إعادة التحميل عند خطأ `409 Conflict`.
  - **اختبارات التكامل (`stage18_shared_materials_and_clock_tolerance_integration.rs`):**
    - تغطية تسامح الـ 120 ثانية مع عدم تراجع `last_valid_time`، 16 طلباً متزامناً لـ `/api/v1/auth/me` دون إنذار كاذب، استمرار رفض التلاعب الحقيقي (+3600 ثانية -> `400 clock_tampered`)، والربط الجماعي لمادة 100 كوب عبر عدة منتجات وفك الربط ومنع تجاوز فرع لفرع آخر (`403 Forbidden`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49420277374` (على Commit `8baab77`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `24s`، `Tauri v2 Desktop Check (Windows)` في `2m14s`، `Rust Workspace + PostgreSQL Tests` في `2m47s` شاملة `clippy -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage18` بما فيها `stage18_shared_materials_and_clock_tolerance_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49420790261` للوسم `v0.2.0-beta.22`: نجح (`15m53s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.22`:
    - `Injezly-Cafe-delta-0.2.0-beta.21-to-0.2.0-beta.22.injzpatch` (`2,587,096` بايت)
    - `Injezly-Cafe-0.2.0-beta.22-app-files.zip` (`16,157,698` بايت)
    - `Injezly-Cafe-0.2.0-beta.22-Windows-x64-Setup.exe` (`51,280,499` بايت)
    - `update-manifest.json` (`3,529` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#16` مغلقة بالإصدار `v0.2.0-beta.22`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### تبسيط المكونات والمنتجات، حساب القدرة البيعية بالمخزون، تدقيق النوافذ المنبثقة، ثبات المنفذ، وإصلاح WebSocket بالمتصفح (`v0.2.0-beta.21` · Issue `#15`) ✅
- **ما تم تنفيذه:**
  - **تبسيط نموذج إضافة وتعديل المنتج (`CatalogManagerPanel.tsx`):**
    - تحويل نافذة إضافة/تعديل المنتج إلى نافذة عريضة (`size="xl"`) بتخطيط من عمودين وتمرير مستقل للمحتوى، مع استبدال الحقول المتداخلة باختيار موجه من 3 أوضاع واضحة (`رصيد مباشر` / `مكونات خام (وصفة)` / `بدون تتبع`) وحساب مباشر للتكلفة والكمية المتاحة التي يكفيها المخزون (`available_servings`).
  - **حساب القدرة البيعية للمكونات الخام في المخزون (`manager_repo.rs`, `web/src/lib/api.ts`, `InventoryWorkspacePanel.tsx`):**
    - إضافة `InventoryRecipeComponent` وحقول `available_servings` و`limiting_material_name` و`recipe_components` على `InventoryItemRow` عبر `hydrate_inventory_servings_conn` دون المساس بسلوك الأصناف ذات المخزون المشترك.
    - عرض عمود `يكفي لـ (القدرة البيعية)` في جداول المخزون للمالك ومدير الفرع مع شارات واضحة (`يعتمد على الوصفة` / `بدون تتبع`) واسم المادة المقيّدة وتفصيل المكونات وزر `إدارة المواد الخام`.
  - **توحيد مقاسات وتخطيط النوافذ المنبثقة عبر النظام (`Dialog.tsx`, `base.css`, وملفات الواجهة):**
    - دعم مقاسات `size?: 'sm' | 'md' | 'lg' | 'xl'` مع رأس وتذييل ثابتين وتمرير داخل `.ids-dialog-body` وتخطيط عمودين `.ids-dialog-split` و`.ids-form-2`.
    - تطبيق التدقيق على نوافذ `CatalogManagerPanel.tsx`، `ModifiersManagerSection.tsx`، `ProductCustomizeDialog.tsx`، `InventoryWorkspacePanel.tsx`، `OwnerWorkspaceView.tsx`، `BranchManagerView.tsx`، `CashierPosView.tsx`، `WaiterFloorView.tsx`، و`PrintersWorkspaceView.tsx`.
  - **ثبات منفذ الخادم وتنبيه التعارض (`crates/cafe-desktop/src/main.rs`, `crates/cafe-api/src/lib.rs`, `printing.rs`, `web/src/lib/api.ts`, `RoleWorkspacePage.tsx`):**
    - إضافة `probe_loopback_injezly_health` وتحديث `bind_smart_listener` لإعادة محاولة `preferred_port` (`8080`) حتى 12×500ms (`6s`)، وقصر المنافذ البديلة على منافذ ثابتة محددة (`[18080, 28080, 38080]`) بدلاً من المنفذ العشوائي `0`، وإضافة `preferred_port` في استجابة معلومات العقدة مع شريط تنبيه قابل للإخفاء عند العمل على منفذ بديل.
  - **إصلاح انقطاع الاتصال الفوري في المتصفح (`realtime.ts`, `auth.tsx`, `web/src/lib/api.ts`):**
    - دعم مصادقة `WebSocket` عبر الكوكيز في تبويبات المتصفح دون اشتراط وجود رمز في `sessionStorage`، وتجاوز مؤقت `pongTimer` عند خمول التبويب (`document.visibilityState === 'hidden'`)، وتجميع تحديثات الحالة في `login()` واستدعاء `getState()` فوراً في `subscribeState`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49404913010` (على Commit `970a62f`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `14s`، `Tauri v2 Desktop Check (Windows)` في `2m14s`، `Rust Workspace + PostgreSQL Tests` في `3m18s` شاملة `clippy -D warnings` وجميع اختبارات `stage1`–`stage17` بما فيها `stage17_inventory_capacity_and_cookie_ws_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49405626305` للوسم `v0.2.0-beta.21`: نجح (`17m2s`) مع توليد ونشر الإصدار على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.21`:
    - `Injezly-Cafe-delta-0.2.0-beta.20-to-0.2.0-beta.21.injzpatch` (`4,680,530` بايت)
    - `Injezly-Cafe-0.2.0-beta.21-app-files.zip` (`16,075,126` بايت)
    - `Injezly-Cafe-0.2.0-beta.21-Windows-x64-Setup.exe` (`51,240,542` بايت)
    - `update-manifest.json` (`3,536` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#15` مغلقة بالإصدار `v0.2.0-beta.21`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### نظام الإضافات المخصص، وصفات المكونات الدائمة، وتنظيف الواجهة التجارية (`v0.2.0-beta.20` · Issue `#14`) ✅
- **ما تم تنفيذه:**
  - **نظام الإضافات المخصص (`0009_modifiers_and_addons.sql`, `modifier_repo.rs`, `owner_repo.rs`, `manager_repo.rs`, `pos_repo.rs`, `ops_repo.rs`, `ModifiersManagerSection.tsx`):**
    - إنشاء جداول مجموعات الإضافات (`modifier_groups`) والخيارات (`modifier_options`) والربط مع الفئات (`category_modifier_groups`) ومع المنتجات (`product_modifier_groups`) وتسجيلها على بنود الطلب والفاتورة (`order_item_modifiers`, `invoice_items.modifiers_text`).
    - دعم الإضافات العالمية للمالك (`/api/v1/owner/modifiers*`) وإضافات الفرع المستقلة لمدير الفرع (`/api/v1/manager/modifiers*`) مع حماية عزل الفروع (`403 Forbidden`)، ودعم اختيار واحد أو متعدد (`single`/`multiple`) وإلزامية المجموعة (`is_required`) والحد الأقصى للاختيارات (`max_selections`)، وربط كل خيار بمادة خام وكمية ووحدة خصم تُخصم عند الطلب وتُعاد عند الإلغاء.
  - **تدفق هجين سريع للكاشير والنادل وعرض الباريستا والطباعة (`ProductCustomizeDialog.tsx`, `CashierPosView.tsx`, `WaiterOrderEditorView.tsx`, `WaiterFloorView.tsx`, `KitchenDisplayView.tsx`, `templates.rs`, `html_templates.rs`, `printing.rs`, `cartSync.ts`):**
    - إضافة الصنف ذي الحجم الواحد والإضافات الاختيارية بضغطة واحدة فورية للحفاظ على سرعة الكاشير، مع زر `+ إضافات` مباشرة على سطر السلة لتعديل الاختيارات في أي وقت، وفتح نافذة الاختيار تلقائياً فقط إذا تعددت الأحجام أو وُجدت مجموعة إضافات إجبارية.
    - عرض الإضافات بوضوح على شاشة المطبخ/الباريستا (`KDS`) وفي تفاصيل الطلبات وإيصالات العميل وبون المطبخ الحراري والـ`HTML`، مع مزامنة أسعار وتوفر الإضافات تلقائياً في السلة عبر `reconcileCartWithCatalog`.
  - **إتاحة مكونات المنتج (الوصفة اختيارياً) بشكل دائم عند الإضافة والتعديل (`CatalogManagerPanel.tsx`):**
    - إظهار قسم `مكونات المنتج (الوصفة - اختياري)` دائماً في نموذج إضافة أو تعديل المنتج سواء للأصناف ذات الحجم الواحد أو متعددة الأحجام حتى لو لم توجد مواد خام مسبقاً، مع زر `+ مادة خام جديدة` سريع داخل النموذج ومعاينة تقديرية لتكلفة المكونات.
  - **تنظيف الواجهة التجارية وإزالة المصطلحات التقنية (`ConnectionStatusPage.tsx`, `LoginPage.tsx`, `RoleWorkspacePage.tsx`, `PrintersWorkspaceView.tsx`, `UpdatesWorkspaceView.tsx`, `ActivationPage.tsx`, `ClockTamperedPage.tsx`):**
    - استبدال رسائل التشغيل التقنية أثناء بدء التشغيل بشاشة تحميل (`Splash Screen`) نظيفة بشعار النظام ومؤشر تحميل هادئ، مع إخفاء تفاصيل الدعم الفني وسجلات التشخيص وإعدادات مصدر التحديث المتقدمة خلف أزرار مطوية عند الحاجة فقط، وإزالة إشارات المطورين والمفاتيح التقنية غير الضرورية (`PostgreSQL`, `Rust`, `Axum`, `WebSocket`, `WebView2`, `HMAC`, وحذف `ComponentKitView.tsx`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49384874273` (على Commit `fdc354f`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `16s`، `Tauri v2 Desktop Check (Windows)` في `1m52s`، `Rust Workspace + PostgreSQL Tests` في `2m49s` شاملة `clippy -D warnings` وجميع اختبارات الوحدة والتكامل `stage1`–`stage16` بما فيها `stage16_modifiers_addons_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49385529384` للوسم `v0.2.0-beta.20`: نجح (`15m20s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.19 → v0.2.0-beta.20`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.20`:
    - `Injezly-Cafe-delta-0.2.0-beta.19-to-0.2.0-beta.20.injzpatch` (`4,104,675` بايت)
    - `Injezly-Cafe-0.2.0-beta.20-app-files.zip` (`16,012,649` بايت)
    - `Injezly-Cafe-0.2.0-beta.20-Windows-x64-Setup.exe` (`51,221,128` بايت)
    - `update-manifest.json` (`3,535` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#14` مغلقة بالإصدار `v0.2.0-beta.20`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### تطوير المخزون الشامل، وحدات القياس والوصفات، إعدادات الفرع، حارس الوردية، استقرار WebSocket، والمدفوع/الباقي بالفاتورة (`v0.2.0-beta.19` · Issue `#13`) ✅
- **ما تم تنفيذه:**
  - **وحدات القياس الـ17 وتحويلاتها والمخزون العشري (`crates/cafe-domain/src/units.rs`, `0008_inventory_units_branch_settings_receipt.sql`, `web/src/lib/units.ts`):**
    - دعم 17 وحدة قياس قياسية (`kg`, `g`, `mg`, `l`, `ml`, `m`, `cm`, `piece`, `cup`, `pack`, `box`, `bottle`, `can`, `bag`, `scoop`, `portion`, `dozen`) مع محرك تحويل دقيق بـ`Decimal` في `Rust` و`TypeScript`، وتحويل كميات المخزون والأصناف إلى `NUMERIC(12,3)` لدعم الكسور (مثل الجرامات والكيلوجرامات والأحجام).
  - **المخزون الشامل للمالك ومدير الفرع والمواد الخام والوصفات (`owner_repo.rs`, `manager_repo.rs`, `pos_repo.rs`, `InventoryWorkspacePanel.tsx`):**
    - إتاحة شاشة مخزون موحدة كاملة للمالك (`Owner`) ومدير الفرع (`Branch Manager`) تشمل مخزون المنتجات، المواد الخام (`inventory_materials` / `branch_material_stock`)، وصفات الأحجام (`variant_stock_recipes`)، المخزون المشترك على مستوى الصنف (`shared_product_stock`)، الخصم المتناسب لكل حجم/وصفة (مثلاً جرامات البُن من مخزون الكيلو أو المليلتر من اللتر)، حد التنبيه الأدنى (`min_stock_level`)، التكلفة لكل وحدة (`cost_per_unit`)، البيع بالوزن العشري في الكاشير (`sell_by_weight`)، والتحويل بين الفروع (`transfer_variant_stock` مع ربط الفرع المستلم تلقائياً).
  - **توحيد كتالوج البطاقات وتبسيط الفئات وصلاحيات مدير الفرع (`CatalogManagerPanel.tsx`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`):**
    - بناء مكوّن البطاقات المرئية الموحد لكل من المالك ومدير الفرع، وتبسيط إضافة الفئة بالاسم فقط مع خيارات إضافية مطوية، وإتاحة إنشاء وتعديل وحذف الفئات والأصناف بالكامل لمدير الفرع داخل نطاق فرعه (`manager_repo.rs`, `manager.rs`).
  - **إعدادات المخزون والوردية وإعدادات الفرع المستقلة (`owner_repo.rs`, `manager_repo.rs`, `pos_repo.rs`, `RoleWorkspacePage.tsx`):**
    - إضافة خيارات `inventory_enabled` (تفعيل/إلغاء نظام المخزون بالكامل)، و`allow_negative_stock` (السماح بالبيع بالسالب)، و`require_open_shift_for_sales` (منع البيع بدون وردية مفتوحة `409 Conflict`)، و`reset_order_counter_on_shift` (تصفير رقم الطلب اليومي `#1` مع كل وردية جديدة).
    - إضافة جدول `branch_settings` وواجهة إعدادات فرعية كاملة لمدير الفرع (`GET/POST /api/v1/manager/settings`, `POST /api/v1/manager/settings/reset`) ترث إعدادات النظام وتتحكم في فرعه فقط.
  - **إصلاح انقطاع `WebSocket` وإظهار المدفوع/الباقي بالفاتورة (`realtime.ts`, `AppShell.tsx`, `crates/cafe-api/src/realtime.rs`, `templates.rs`, `html_templates.rs`, `CashierPosView.tsx`, `PrintersWorkspaceView.tsx`):**
    - إضافة فحص نبض `WebSocket` كل 15 ثانية بمهلة رد 8 ثوانٍ ومحاولة إعادة اتصال مستمرة مع مستمعي استيقاظ النظام والشبكة (`online`/`focus`/`visibilitychange`) وPing دوري من الخادم (30 ثانية) وإعادة تحميل عند `ws_reconnected` وزر إعادة اتصال يدوي في الشريط العلوي.
    - حفظ `amount_paid` و`change_amount` في الفاتورة وعرضهما في الإيصال الحراري والـ`HTML` مع خيارات منفصلة لكل صف في محرر تصميم الفاتورة عند الكاشير (`show_amount_paid`, `show_change_amount`, `show_payment_method`, `show_discount_row`, `show_tax_row`, `show_service_charge_row`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49324156455` (على Commit `1356ae1`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `17s`، `Tauri v2 Desktop Check (Windows)` في `2m9s`، `Rust Workspace + PostgreSQL Tests` في `3m17s` شاملة `clippy -D warnings` واختبارات `cafe-domain`/`cafe-printer` وجميع اختبارات التكامل `stage1`–`stage15` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49324946671` للوسم `v0.2.0-beta.19`: نجح (`15m30s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.18 → v0.2.0-beta.19`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.19`:
    - `Injezly-Cafe-delta-0.2.0-beta.18-to-0.2.0-beta.19.injzpatch` (**4.75 MB** / `4,975,985` بايت)
    - `Injezly-Cafe-0.2.0-beta.19-app-files.zip` (**14.91 MB** / `15,635,579` بايت)
    - `Injezly-Cafe-0.2.0-beta.19-Windows-x64-Setup.exe` (**48.71 MB** / `51,073,148` بايت)
    - `update-manifest.json` (`3,687` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#13` مغلقة بالإصدار `v0.2.0-beta.19`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### تحديثات الواجهة، قسم الطيارين، تعديل طلبات الباريستا، ومحرر قالب الفاتورة عند الكاشير (`v0.2.0-beta.18` · Issue `#12`) ✅
- **ما تم تنفيذه:**
  - **إعادة تصميم نظام الإشعارات وإصلاح وضوح مربعات الإدخال (`Toast.tsx`, `base.css`, `ProfileWorkspaceView.tsx`):**
    - نقل الإشعارات (Toasts) إلى أعلى المنتصف بهوية النظام البصرية وحركة نزول/ارتفاع سلسة وشريط تقدم وأيقونة وزر إغلاق.
    - معالجة وضوح حقول الإدخال `.ids-input` المستقلة واختيارات `<select>` عبر خلفية وحدود واضحة مع إعادة تنسيق شاشة الملف الشخصي لاستخدام مكوّن `<Input />`.
  - **تحسينات شاملة لنقطة بيع الكاشير (`CashierPosView.tsx`, `pos.css`, `RoleWorkspacePage.tsx`, `pos_repo.rs`, `pos.rs`):**
    - إتاحة إضافة المنتج للسلة بالضغط على كامل بطاقة المنتج، وإضافة حقل ملاحظة مستقل لكل صنف في السلة يطبع في فاتورة العميل وبون الباريستا، مع حفظ مسودة السلة مؤقتاً في `sessionStorage` عند التنقل بين الشاشات، وإعادة تصميم بطاقة التوصيل داخل السلة بشكل مدمج.
    - إضافة زر تعديل للطلبات المفتوحة/قيد التحضير لدى الباريستا لإعادتها إلى السلة وتعديل أصنافها وملاحظاتها وبيانات العميل والطيار ثم حفظها مع إعادة حالتها إلى `pending` عند الحاجة للباريستا.
    - إضافة تبويب وقسم متكامل **الطيارين (`drivers`)** في القائمة الجانبية للكاشير للإنشاء والتعديل والتفعيل/التعطيل وعرض مؤشرات الأداء ومتابعة التوصيلات الجارية.
  - **إزالة طلبات الطاولات من شاشة الباريستا (`ops_repo.rs`, `KitchenDisplayView.tsx`):**
    - تمكين الباريستا من إنهاء/إخفاء طلبات الصالة (`dine_in`) من شاشة KDS بالزر أو النقر المزدوج أو رقم الطلب + `Enter`/`Space` مع الإبقاء على الطلب/الطاولة مفتوحة للحساب لدى الكاشير.
  - **نقل إعدادات الطباعة وتخصيص قالب الفاتورة وحجم QR للكاشير (`templates.rs`, `html_templates.rs`, `owner_repo.rs`, `printing.rs`, `PrintersWorkspaceView.tsx`, `printers.css`, `OwnerWorkspaceView.tsx`):**
    - نقل إعدادات الطباعة والشعار وQR وتدفق الباريستا من إعدادات الأدمن إلى تبويب الطباعة لدى الكاشير (`GET/POST /api/v1/printers/settings`) مع شريط توجيهي في إعدادات المالك.
    - إضافة محرر تفاعلي لترتيب ومحاذاة عناصر رأس الفاتورة (يمين/وسط/يسار)، وتموضع بيانات الطلب والعميل، والتحكم في إظهار/إخفاء أعمدة الجداول في الفاتورة والبون، وشريط تحكم بحجم `QR Code` (`12mm`–`55mm`) مع انعكاس فوري في المعاينة والطباعة الفعلية.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49153116314` (على Commit `a242c58`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `13s`، `Tauri v2 Desktop Check (Windows)` في `1m45s`، `Rust Workspace + PostgreSQL Tests` في `2m30s` شاملة `clippy -D warnings` واختبارات `cafe-printer` وجميع اختبارات التكامل `stage1`–`stage14` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49153409145` للوسم `v0.2.0-beta.18`: نجح (`15m50s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.17 → v0.2.0-beta.18`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.18`:
    - `Injezly-Cafe-delta-0.2.0-beta.17-to-0.2.0-beta.18.injzpatch` (**2.85 MB** / `2,991,212` بايت)
    - `Injezly-Cafe-0.2.0-beta.18-app-files.zip` (**14.30 MB** / `14,999,644` بايت)
    - `Injezly-Cafe-0.2.0-beta.18-Windows-x64-Setup.exe` (**48.43 MB** / `50,784,794` بايت)
    - `update-manifest.json` (`3,660` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#12` مغلقة بالإصدار `v0.2.0-beta.18`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### الحل النهائي لمشكلة اتصال الواجهة المحلية (`NETWORK_UNREACHABLE / Failed to fetch`) (`v0.2.0-beta.17` · Issue `#11`) ✅
- **ما تم تنفيذه:**
  - **تشخيص السبب الجذري في تقرير جهاز المستخدم (`stage: "ready"` + `server_listening: true` مع فشل `Failed to fetch`):**
    - قد يمنع Windows / WebView2 اتصال `https://tauri.localhost` بـ `http://127.0.0.1:8080` بسبب اختطاف المنفذ محلياً (`127.0.0.1:8080` مع `0.0.0.0:8080`)، أو قيود Private Network Access (PNA)، أو اعتراض HTTP Proxy / VPN / برنامج الحماية لحركة `loopback`.
  - **ترويسات CORS Private Network Access وهوية الجلسة (`crates/cafe-api/src/lib.rs`):**
    - إضافة معرّف جلسة فريد `instance_id` داخل `AppState` وتمرير ترويستَي `Access-Control-Allow-Private-Network: true` و`x-injezly-instance-id` كطبقات خارجية بعد `CorsLayer` (لـ `OPTIONS` preflight واستجابات `API` الفعلية) مع اختبار وحدة للتحقق من وجودهما.
  - **جسر Tauri IPC داخلي غير معتمد على Loopback + اختيار منفذ ذكي (`crates/cafe-desktop/src/ipc_bridge.rs`, `main.rs`, `diagnostics.rs`):**
    - بناء `EmbeddedRouterBridge` وأمر Tauri `desktop_api_request` لتمرير طلبات `/api/v1/*` مباشرة داخل العملية إلى `axum::Router::oneshot` مع بث أحداث Realtime إلى النافذة عبر حدث `injezly:realtime`.
    - حقن `--proxy-bypass-list=127.0.0.1;localhost;[::1]` عبر `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` عند الإقلاع لتجاوز بروكسي ويندوز تلقائياً.
    - تفعيل التبديل التلقائي عبر منافذ مرشحة (`[8080, 18080, 28080, 38080, 0]`) مع استباق رصد المنافذ المحتجزة على `127.0.0.1` وإجراء `self_probe` للتحقق من `x-injezly-instance-id` وتسجيل `actual_port` و`ipc_bridge_ready` و`self_probe_ok` و`windows_proxy` في `DesktopDiagnostics`.
  - **مزامنة المنفذ والتحويل التلقائي للـ IPC في الواجهة (`web/src/lib/api.ts`, `realtime.ts`, `auth.tsx`, `ConnectionStatusPage.tsx`):**
    - مزامنة `actual_port` تلقائياً من تشخيص التطبيق، والتحويل الفوري لاستدعاءات `API` والتنزيلات الثنائية إلى `desktop_api_request` عند فشل `fetch` المحلي أو استجابة خادم أجنبي لا يحمل `x-injezly-instance-id`، مع إظهار تفاصيل التشخيص الجديدة في `ConnectionStatusPage`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49044584498` (على Commit `acdea5b`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `20s`، `Tauri v2 Desktop Check (Windows)` في `2m0s`، `Rust Workspace + PostgreSQL Tests` في `2m39s` شاملة `clippy -D warnings` واختبارات وحدة `ipc_bridge` وترويسات `PNA` وجميع اختبارات التكامل و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49044864987` للوسم `v0.2.0-beta.17`: نجح (`10m48s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.16 → v0.2.0-beta.17`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.17`:
    - `Injezly-Cafe-delta-0.2.0-beta.16-to-0.2.0-beta.17.injzpatch` (**3.84 MB** / `4,022,751` بايت)
    - `Injezly-Cafe-0.2.0-beta.17-app-files.zip` (**14.10 MB** / `14,786,893` بايت)
    - `Injezly-Cafe-0.2.0-beta.17-Windows-x64-Setup.exe` (**48.33 MB** / `50,682,300` بايت)
    - `update-manifest.json` (`3,655` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#11` مغلقة بالإصدار `v0.2.0-beta.17`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### نظام الوردية وتقاريرها (حراري/A4)، إدخال الطيّار، وإنهاء التوصيل بالكيبورد للباريستا (`v0.2.0-beta.16` · Issue `#10`) ✅
- **ما تم تنفيذه:**
  - **دورة حياة الوردية الكاملة للكاشير وتقاريرها (`0007_shifts_and_delivery_drivers.sql`, `pos_repo.rs`, `pos.rs`, `CashierPosView.tsx`):**
    - إنشاء جدول `cashier_shifts` وربط `shift_id` تلقائياً بالطلبات والفواتير، مع واجهة لفتح الوردية برصيد افتتاحي ومتابعتها حياً حتى يضغط الكاشير **إغلاق الوردية** ويدخل الجرد الفعلي للدرج ويُحتسب الفارق (العجز/الزيادة) وتفاصيل طرق الدفع وأنواع الطلبات والأصناف والطيارين وسجل الورديات السابقة.
    - بناء قوالب تقرير الوردية (`render_shift_report`, `build_shift_report_html_with_layout` في `crates/cafe-printer`) بصيغتين: **حرارية (58/80mm عبر نظام Auto وManual المدمج)** و**مكتبية `A4`** مع معاينة PDF مطابقة وطباعة فورية عبر `/api/v1/print/shift-report/{id}` و`/html`.
  - **إدارة وإدخال اسم الطيّار (`delivery_drivers`, `pos_repo.rs`, `pos.rs`, `CashierPosView.tsx`):**
    - إضافة جدول `delivery_drivers` مع حقل واختصارات سريعة لاسم الطيّار أثناء إنشاء طلب التوصيل في نقطة البيع ونافذة لإدارة دليل طياري الفرع (`GET/POST/DELETE /api/v1/pos/drivers`) وتعيين/تعديل الطيّار عبر `POST /api/v1/pos/orders/{id}/driver`.
  - **إزالة طلبات التوصيل من شاشة الباريستا بالكيبورد (`ops_repo.rs`, `ops.rs`, `KitchenDisplayView.tsx`):**
    - دعم إخفاء طلبات التوصيل من شاشة الباريستا عند إدخال رقم الطلب اليومي ثم الضغط على `Enter` أو `Space` (أو النقر المزدوج/الزر) مع تحويل حالتها إلى `ready` وإبقائها مفتوحة لدى الكاشير لإكمال التسليم والتحصيل.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49030036441` (على Commit `acfd85f`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `14s`، `Tauri v2 Desktop Check (Windows)` في `1m41s`، `Rust Workspace + PostgreSQL Tests` في `2m43s` شاملة `clippy -D warnings` وترحيل `0007` وجميع اختبارات التكامل `stage1`–`stage14` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49030335332` للوسم `v0.2.0-beta.16`: نجح (`15m58s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.15 → v0.2.0-beta.16`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.16`:
    - `Injezly-Cafe-delta-0.2.0-beta.15-to-0.2.0-beta.16.injzpatch` (**2.81 MB** / `2,943,811` بايت)
    - `Injezly-Cafe-0.2.0-beta.16-app-files.zip` (**14.14 MB** / `14,823,264` بايت)
    - `Injezly-Cafe-0.2.0-beta.16-Windows-x64-Setup.exe` (**48.33 MB** / `50,679,307` بايت)
    - `update-manifest.json` (`3,638` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#10` مغلقة بالإصدار `v0.2.0-beta.16`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### معاينة PDF مطابقة 100% لمحرك الطباعة وضبط تلقائي حي من تعريف الطابعة (`v0.2.0-beta.15` · Issue `#9`) ✅
- **ما تم تنفيذه:**
  - **قراءة مقاييس تعريف الطابعة مباشرة عبر Windows GDI (`crates/cafe-printer/src/transport.rs`, `driver_profile.rs`):**
    - إضافة فاحص `gdi32.dll` (`CreateDCW` + `GetDeviceCaps` لقيم `PHYSICALWIDTH`, `PHYSICALHEIGHT`, `HORZRES`, `VERTRES`, `PHYSICALOFFSETX/Y`, `LOGPIXELSX/Y`) لاستخراج العرض الفعلي للورقة، والمنطقة القابلة للطباعة، والهوامش الفيزيائية للعتاد بدقة `0.1mm`.
    - إعادة بناء محرك الضبط التلقائي (`layout_from_driver_metrics`) ليعتمد أولاً على المقاييس الهندسية الحقيقية من تعريف الطابعة (`DEVMODE`) بدلاً من تخمين الاسم فقط، مع تحذير ذكي عندما يكون تعريف الطابعة الحرارية مضبوطاً على ورق `A4` داخل ويندوز.
    - توسيع ترحيل قاعدة البيانات (`0006_printer_flexible_width.sql`, `printer_repo.rs`) للسماح بعرض ورق مرن (`40..=250mm`) ومنطقة طباعة (`35..=250mm`).
  - **توحيد خط الطباعة الفعلي مع معاينة PDF فورية مطابقة 100% (`crates/cafe-desktop/src/silent_print.rs`, `html_templates.rs`, `cafe-api/src/printing.rs`):**
    - توحيد هندسة الورقة وإعدادات `ICoreWebView2PrintSettings` بين `ICoreWebView2_16::Print` و`ICoreWebView2_7::PrintToPdf` وإزالة قواعد `@page { size }` و`zoom` في العرض الشاشي حتى تطابق المعاينة المخرجات الورقية الفعليّة حرفياً.
    - تحديث مسار `POST /api/v1/printers/preview-layout` والطباعة الفعلية لإعادة حساب المقاسات الحية من الدرايفر في وضع التلقائي وإرجاع `pdf_base64` و`preview_engine` و`driver_metrics` و`applied_layout`.
  - **تحديث واجهة معايرة الطابعات (`web/src/lib/api.ts`, `PrintersWorkspaceView.tsx`, `printers.css`):**
    - عرض معاينة PDF الفعلية الصادرة من WebView2 داخل نافذة المعايرة مع شارة التطابق `WYSIWYG` وشريط مقاييس الدرايفر الحية (الورق الفعلي، المنطقة القابلة للطباعة، `DPI`، هامش العتاد) وزر **حفظ واختبار الطباعة** مباشرة من داخل النافذة دون إهدار ورق.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49024259861` (على Commit `121d412`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في `13s`، `Tauri v2 Desktop Check (Windows)` في `1m38s`، `Rust Workspace + PostgreSQL Tests` في `2m9s` شاملة `clippy -D warnings` وترحيل `0006` واختبارات `stage1`–`stage13` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49024509837` للوسم `v0.2.0-beta.15`: نجح (`10m37s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.14 → v0.2.0-beta.15`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.15`:
    - `Injezly-Cafe-delta-0.2.0-beta.14-to-0.2.0-beta.15.injzpatch` (**3.53 MB** / `3,699,573` بايت)
    - `Injezly-Cafe-0.2.0-beta.15-app-files.zip` (**13.88 MB** / `14,554,275` بايت)
    - `Injezly-Cafe-0.2.0-beta.15-Windows-x64-Setup.exe` (**48.22 MB** / `50,564,607` بايت)
    - `update-manifest.json` (`3,576` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#9` مغلقة بالإصدار `v0.2.0-beta.15`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### الضبط الذكي لحجم الطباعة عبر التعريف والتحكم اليدوي وتبسيط الإعدادات (`v0.2.0-beta.14` · Issue `#8`) ✅
- **ما تم تنفيذه:**
  - **محرك التعرف الذكي على تعريفات طابعات ويندوز ومعايرتها (`crates/cafe-printer/src/driver_profile.rs`, `transport.rs`):**
    - إضافة فاحص تفصيلي لطابعات ويندوز (`Get-Printer` + `Get-PrintConfiguration` + `Win32_Printer`) يقرأ اسم الطابعة والتعريف ومقاس الورق ودقة الطباعة `DPI` ويصنّفها تلقائياً إلى `thermal_80` أو `thermal_58` أو `a4_office` أو `pdf_virtual` مع اقتراح القيم المثلى للمقاسات وقص الورق وفتح الدرج.
  - **إصلاح مشكلة تضخم الطباعة وإتاحة التخصيص الكامل (`0005_printer_layout_settings.sql`, `printer_repo.rs`, `html_templates.rs`, `silent_print.rs`):**
    - استبدال المقاسات الكبيرة الثابتة (`5mm`/`1.5pt`) بقيم متناسبة دقيقة مبنية على منطقة الطباعة الفعلية (`72mm` لرول `80mm`، و`48mm` لرول `58mm`)، وتطبيق `SetScaleFactor` وحجم الصفحة الحقيقي داخل `WebView2`، وقياس ارتفاع `.invoice-container` الفعلي دون احتساب ارتفاع النافذة الخفية.
    - حفظ 10 خصائص معايرة لكل طابعة (`driver_name`, `printer_kind`, `auto_layout`, `printable_width_mm`, `font_size_px`, `font_weight`, `border_width_pt`, `margin_mm`, `print_scale`, `line_height_pct`).
  - **مسار المعاينة الفورية وتبسيط واجهة الكاشير (`printing.rs`, `stage13_embedded_html_printing_integration.rs`, `PrintersWorkspaceView.tsx`, `printers.css`, `Dialog.tsx`):**
    - إضافة مسار `POST /api/v1/printers/preview-layout` لعرض معاينة حية فورية لفاتورة العميل وبون المطبخ مع تغيّر المنزلقات.
    - إعادة تصميم شاشة الطابعات بلغة عربية مبسطة وبطاقات اختيار فوري للطابعات المتصلة (استخدام للكاشير / استخدام للمطبخ بضغطة واحدة) ونافذة مزدوجة العمود تضم التبديل بين **الضبط التلقائي الذكي** و**التحكم اليدوي الكامل** مع معاينة فورية، مع طي الخيارات المتقدمة والشبكية.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `49019413256` (على Commit `655aad0`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في 11ث، `Tauri v2 Desktop Check (Windows)` في 1د49ث، `Rust Workspace + PostgreSQL Tests` في 3د2ث شاملة `clippy -D warnings` وترحيل `0005` وجميع اختبارات التكامل `stage1`–`stage13` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `49019770823` للوسم `v0.2.0-beta.14`: نجح (`12m33s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.13 → v0.2.0-beta.14`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.14`:
    - `Injezly-Cafe-delta-0.2.0-beta.13-to-0.2.0-beta.14.injzpatch` (**3.71 MB** / `3,886,353` بايت)
    - `Injezly-Cafe-0.2.0-beta.14-app-files.zip` (**13.80 MB** / `14,468,995` بايت)
    - `Injezly-Cafe-0.2.0-beta.14-Windows-x64-Setup.exe` (**48.19 MB** / `50,534,766` بايت)
    - `update-manifest.json` (`3,564` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#8` مغلقة بالإصدار `v0.2.0-beta.14`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### إصلاح تعذر تشغيل الخادم المحلي ونظام التشخيص التلقائي للأخطاء (`v0.2.0-beta.13` · Issue `#7`) ✅
- **ما تم تنفيذه:**
  - **إصلاح تجاوز قاعدة البيانات المدمجة عبر ملف `.env` قديم ومهلة البدء (`crates/cafe-desktop/src/main.rs`, `embedded_pg.rs`, `crates/cafe-server/src/main.rs`):**
    - منع تحميل `%LOCALAPPDATA%\InjezlyCafe\.env` عند استخدام مسار البيانات الأساسي `C:\ProgramData\InjezlyCafe` مع تسجيل تحذير وتوثيق مسار الملف المُتجاهَل في `boot.log` والتقرير التشخيصي، لمنع حقن `DATABASE_URL` قديم يعطّل تشغيل PostgreSQL 16 المدمج.
    - تقليص محاولات اتصال `create_pool` قبل ربط خادم HTTP والخروج الفوري عند `Connection refused` للروابط الخارجية حتى يرتبط خادم Rust على `0.0.0.0:8080` فوراً ويُظهر الخطأ الدقيق عبر `/api/v1/health` بدلاً من مهلة `OFFLINE`.
    - إضافة طوابع زمنية UTC في `boot.log` وحجب كلمة مرور قاعدة البيانات (`mask_database_url`) في جميع السجلات والتقارير.
  - **محرك التشخيص التلقائي عبر Tauri IPC ومسار الصحة (`crates/cafe-desktop/src/diagnostics.rs`, `crates/cafe-api/src/lib.rs`):**
    - إضافة أمر `get_desktop_diagnostics` وواجهة `DiagnosticsStore` لتتبع مراحل الإقلاع الحية (`initializing` → `starting_postgres` → `connecting_db` → `running_migrations` → `binding_server` → `ready`/`db_error`/`error`) وتصنيف الأعطال بأكواد واضحة (`PORT_IN_USE`, `EXTERNAL_DB_UNREACHABLE`, `PG_START_FAILED`, `PG_INITDB_FAILED`, `PG_BIN_MISSING`, `DB_CONNECTION_FAILED`, إلخ) مع سبب وخطوة حل مقترحة بالعربية والإنجليزية.
    - توسيع `HealthResponse` بحقول `database_error_code` و`database_source` و`suggested_fix_ar` و`suggested_fix_en`.
  - **شاشة التشخيص التلقائي ومعاينة السجلات (`web/src/lib/api.ts`, `web/src/lib/auth.tsx`, `web/src/pages/ConnectionStatusPage.tsx`, `RoleWorkspacePage.tsx`):**
    - قراءة التشخيص الحي من النواة حتى عند تعذّر HTTP، وإظهار كود العطل والسبب الدقيق والحل المقترح وتفاصيل المنافذ وقاعدة البيانات وعارض سجلات `boot.log` و`pg.log` الحية وزر **نسخ تقرير التشخيص** بضغطة واحدة.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `48678338669` (على Commit `487f5b7`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في 9ث، `Tauri v2 Desktop Check (Windows)` في 1د46ث، `Rust Workspace + PostgreSQL Tests` في 3د2ث شاملة `clippy -D warnings` واختبارات التكامل والتوحيد و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `48678866503` للوسم `v0.2.0-beta.13`: نجح (`15m26s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.12 → v0.2.0-beta.13`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.13`:
    - `Injezly-Cafe-delta-0.2.0-beta.12-to-0.2.0-beta.13.injzpatch` (**3.55 MB** / `3,723,322` بايت)
    - `Injezly-Cafe-0.2.0-beta.13-app-files.zip` (**13.73 MB** / `14,395,934` بايت)
    - `Injezly-Cafe-0.2.0-beta.13-Windows-x64-Setup.exe` (**48.16 MB** / `50,502,382` بايت)
    - `update-manifest.json` (`3,642` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#7` مغلقة بالإصدار `v0.2.0-beta.13`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### محرك الطباعة الصامت المدمج (بديل QZ Tray) وقوالب الفاتورة وبون المطبخ (`v0.2.0-beta.12` · Issue `#6`) ✅
- **ما تم تنفيذه:**
  - **توسعة قاعدة البيانات والمستودعات (`0004_printer_html_mode.sql`, `printer_repo.rs`, `pos_repo.rs`):**
    - إضافة عمود `print_mode` (`html_silent` / `escpos_raw`) لجدول `printers` مع تعيين افتراضي ذكي (`html_silent` لطابعات `windows_spooler`/`preview_only` و`escpos_raw` لطابعات `network_tcp`/`raw_device`).
    - إثراء `InvoiceReceipt` و`PosConfig` ببيانات الفرع (`address`, `phone`) وبيانات الطلب (`order_type`, `table_number`, `waiter_name`, `customer_*`, `driver_name`) وتنسيق الوقت (`time_format`) و`QR SVG` التلقائي عند خلو رابط `qr_code_url`.
  - **قوالب الفاتورة وبون المطبخ المطابقة للنظام القديم (`crates/cafe-printer/src/html_templates.rs`, `templates.rs`, `transport.rs`):**
    - بناء قوالب HTML/CSS مطابقة بالكامل لتصميم وقياسات النظام القديم (`80mm` و`58mm`، حدود `1.5pt solid #000000`، أحجام الخطوط `5mm`/`4.5mm`/`3.5mm`، أحجام الشعار `15mm`/`19mm`/`25mm`، جدول الفاتورة ذو 5 أعمدة، جدول بون المطبخ/الباريستا ذو 4 أعمدة، `QR Code` SVG `20mm×20mm`، وتذييل `powered by injezly` / `phone: 01096352154`).
    - إضافة واجهة `HtmlPrintBackend` ومضاعفة الإخراج بحيث يولّد `RenderedPrintJob` كلاً من بايتات `ESC/POS` ومستند `HTML` الكامل معاً.
  - **محرك الطباعة الصامت المدمج داخل تطبيق سطح المكتب (`crates/cafe-desktop/src/silent_print.rs`, `main.rs`, `Cargo.toml`):**
    - دمج محرك طباعة HTML صامت متسلسل داخل `InjezlyCafe.exe` بدون أي تطبيق خارجي (بديل QZ Tray) باستخدام واجهات `WebView2` الأصلية (`ICoreWebView2_16::Print` + `ICoreWebView2PrintSettings2`) على نافذة خفية `injezly-print-worker` مع قياس الارتفاع الفعلي للرول وإرسال نبضة فتح درج النقدية عند الطباعة الصامتة للفواتير وإغلاق النظيف للنافذة الخفية عند إغلاق التطبيق.
  - **مسارات المعاينة والطباعة والواجهة (`printing.rs`, `lib.rs`, `stage13_embedded_html_printing_integration.rs`, `PrintersWorkspaceView.tsx`, `CashierPosView.tsx`, `WaiterFloorView.tsx`):**
    - إضافة مسارات `GET /api/v1/print/receipt/{invoice_id}/html` و`GET /api/v1/print/kitchen/{order_id}/html`، ودعم اختيار `print_mode` في إعدادات الطابعات ومؤشر جاهزية المحرك المدمج، ومعاينة الفاتورة وبون المطبخ بالـ `iframe` وطباعتهما مباشرة من الكاشير والنادل.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `48611330191` (على Commit `85afbbf`): نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في 16ث، `Tauri v2 Desktop Check (Windows)` في 7د42ث، `Rust Workspace + PostgreSQL Tests` في 5د46ث شاملة `clippy -D warnings` وجميع اختبارات التكامل `stage1`–`stage13` شاملة `stage13_embedded_html_printing_integration` و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `48613035943` للوسم `v0.2.0-beta.12`: نجح (`9m31s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.11 → v0.2.0-beta.12`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.12`:
    - `Injezly-Cafe-delta-0.2.0-beta.11-to-0.2.0-beta.12.injzpatch` (**3.79 MB** / `3,971,514` بايت)
    - `Injezly-Cafe-0.2.0-beta.12-app-files.zip` (**13.64 MB** / `14,305,848` بايت)
    - `Injezly-Cafe-0.2.0-beta.12-Windows-x64-Setup.exe` (**48.14 MB** / `50,483,548` بايت)
    - `update-manifest.json` (`3,634` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#6` مغلقة بالإصدار `v0.2.0-beta.12`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### دورة التحصيل والتوصيل وشاشة الكاشير الواحدة ولوحة الباريستا وضبط الصلاحيات (`v0.2.0-beta.11` · Issue `#5`) ✅
- **ما تم تنفيذه:**
  - **فصل حالة الدفع عن حالة التحضير وتتبّع الطيارين (`0003_order_workflow_and_delivery.sql`, `enums.rs`, `pos_repo.rs`, `pos.rs`):**
    - إضافة `payment_status` (`unpaid`/`paid`) و`driver_name` و`barista_dismissed_at` و`requires_barista`، وحالة الطلب `OutForDelivery` (`out_for_delivery`).
    - طلبات التيك أواي المدفوعة ذات الأصناف المحضّرة تبقى `pending` لدى الباريستا دون أن تظل معلقة في فواتير الكاشير غير المدفوعة، بينما الأصناف الجاهزة (`requires_barista = false`) تُغلق فوراً `completed`.
    - مسار توصيل متكامل: الدفع عند الاستلام (`COD`) أو الدفع المسبق، تسليم الطلب للطيّار (`POST /api/v1/pos/orders/{id}/dispatch`)، استلام الحساب النقدي من الطيّار وإغلاق الطلب (`pay_order`) أو تأكيد تسليم المدفوع مقدماً (`POST /api/v1/pos/orders/{id}/complete-delivery`).
  - **نقطة بيع ذات شاشة واحدة ومزامنة السلة اللحظية (`CashierPosView.tsx`, `WaiterOrderEditorView.tsx`, `cartSync.ts`):**
    - إزالة نافذة الدفع المنبثقة للطلبات الجديدة ودمج وسيلة الدفع والخصم واعتماد المدير والباقي النقدي والأزرار الذكية داخل الشاشة الواحدة أسفل السلة، وإزالة زر «تحديث الرصيد».
    - مزامنة لحظية لأسعار وتوفر أصناف السلة المفتوحة عبر `WebSocket` (`reconcileCartWithCatalog`) قبل إتمام الطلب.
  - **إعدادات الباريستا والطباعة التلقائية وشاشة الباريستا متعددة الأرقام (`owner_repo.rs`, `ops_repo.rs`, `ops.rs`, `printing.rs`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`, `KitchenDisplayView.tsx`):**
    - إضافة 6 إعدادات تشغيل قابلة للتخصيص لدى المالك (مع تفعيل الطباعة التلقائية لبون المطبخ وفاتورة الزبون كوضع افتراضي `ticket_only`)، وحقل `requires_barista` في نماذج الأصناف للمالك ومدير الفرع.
    - دعم كتابة رقم الطلب اليومي متعدد الخانات (`50` + `Enter`) وقارئ الباركود و`Space` والأسهم والنقر المزدوج والتراجع خلال 60 ثانية وتبويب «المنتهية خلال آخر ساعة» لطلبات التيك أواي المدفوعة، مع بقاء الصالة والتوصيل للقراءة فقط.
  - **فصل صلاحيات الطابعات وصالة النادل (`printing.rs`, `ops.rs`, `pos.rs`, `RoleWorkspacePage.tsx`, `PrintersWorkspaceView.tsx`, `WaiterFloorView.tsx`):**
    - قصر قسم وإدارة الطابعات وطباعة الإيصالات على حساب الكاشير فقط (`403` للمالك ومدير الفرع مع حذف التبويب لديهما).
    - جعل صالة الطاولات والحجوزات والطلبات للعرض فقط لدى مدير الفرع والمالك (`403` لعمليات التعديل) مع الإبقاء على صلاحية اعتماد/رفض طلبات الطاولات الإضافية.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47945870104`: نجحت جميع الوظائف الثلاث (`Frontend` في 21ث، `Tauri v2 Desktop Check (Windows)` في 2د12ث، `Rust Workspace + PostgreSQL Tests` شاملة `clippy` وجميع اختبارات التكامل `stage1`–`stage12` شاملة `stage12_workflow_pos_barista_integration` و`cargo fmt` في 2د41ث).
  - `Release Build (Alpha / Beta / Stable)` Run `47946357907` للوسم `v0.2.0-beta.11`: نجح (`18m27s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.10 → v0.2.0-beta.11`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.11`:
    - `Injezly-Cafe-delta-0.2.0-beta.10-to-0.2.0-beta.11.injzpatch` (**2.77 MB** / `2,900,914` بايت)
    - `Injezly-Cafe-0.2.0-beta.11-app-files.zip` (**13.52 MB** / `14,174,251` بايت)
    - `Injezly-Cafe-0.2.0-beta.11-Windows-x64-Setup.exe` (**47.93 MB** / `50,255,333` بايت)
    - `update-manifest.json` (`3,612` بايت) و`SHA256SUMS.txt` (`439` بايت)
- **أين توقفنا:**
  - التذكرة `#5` مغلقة بالإصدار `v0.2.0-beta.11`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### تحويل النظام بالكامل إلى WebSocket الثنائي والمزامنة اللحظية الشاملة (`v0.2.0-beta.10` · Issue `#4`) ✅
- **ما تم تنفيذه:**
  - **قناة `/ws/app` الثنائية وموجّه البث الشامل (`realtime.rs`, `lib.rs`, `Cargo.toml`):**
    - توسيع `RealtimeHub` لدعم البث العام لجميع الجلسات والفروع (`publish_global`) وبث جميع الفروع لحساب المالك (`all_branches_tx`) مع الحفاظ على التوافق الكامل مع `/ws/branch`.
    - تنفيذ معاملات `rpc_req` → `rpc_res` المتوازية عبر WebSocket باستخدام `execute_ws_rpc` و`build_api_router` (بنفس صلاحيات وفحوصات الخادم وتبديل الفرع الديناميكي `subscribe` للمالك).
  - **تغطية البث اللحظي لجميع معاملات الخادم (`owner.rs`, `manager.rs`, `auth.rs`, `updater.rs`, `pos.rs`):**
    - إضافة البث اللحظي لجميع عمليات المالك (الفروع، الفئات، الأصناف، المستخدمين، الإعدادات العامة، العملات، النسخ الاحتياطية) والملف الشخصي وكلمات المرور ونظام التحديثات وإعادة تعيين كلمة مرور الموظفين وتحديث المخزون في البيع المباشر.
  - **تحويل طبقة الاتصال وجميع الشاشات إلى WebSocket (`realtime.ts`, `api.ts`, `auth.tsx`, `RoleWorkspacePage.tsx`, `OwnerWorkspaceView.tsx`, `BranchManagerView.tsx`, `CashierPosView.tsx`, `WaiterFloorView.tsx`, `KitchenDisplayView.tsx`, `PrintersWorkspaceView.tsx`, `ProfileWorkspaceView.tsx`, `UpdatesWorkspaceView.tsx`):**
    - تشغيل اتصال `WebSocket` وحيد مستمر لكل جلسة لتنفيذ جميع الطلبات والمعاملات الموثّقة (`GET`/`POST`) وتحديث الفروع وبيانات الحساب لحظياً مع `useRealtimeReload` المانع لإسقاط الأحداث المتزامنة ومؤشر الاتصال المباشر (`مباشر · WS`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47908172651`: نجحت جميع الوظائف الثلاث (`Frontend` في 20ث، `Tauri v2 Desktop Check (Windows)` في 1د51ث، `Rust Workspace + PostgreSQL Tests` شاملة `clippy` واختبارات التكامل من المرحلة 1 إلى 11 `stage11_websocket_system_integration` و`cargo fmt` في 4د42ث).
  - `Release Build (Alpha / Beta / Stable)` Run `47909226217` للوسم `v0.2.0-beta.10`: نجح (`25m41s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.9 → v0.2.0-beta.10`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.10`:
    - `Injezly-Cafe-delta-0.2.0-beta.9-to-0.2.0-beta.10.injzpatch` (**3.15 MB** / `3,306,333` بايت)
    - `Injezly-Cafe-0.2.0-beta.10-app-files.zip` (**13.30 MB** / `13,944,402` بايت)
    - `Injezly-Cafe-0.2.0-beta.10-Windows-x64-Setup.exe` (**47.84 MB** / `50,166,962` بايت)
    - `update-manifest.json` (`3,561` بايت) و`SHA256SUMS.txt` (`438` بايت)
- **أين توقفنا:**
  - التذكرة `#4` مغلقة بالإصدار `v0.2.0-beta.10`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### تطوير واجهة النادل وصفحة تعديل الطلبات وقراءة الباريستا وضبط الحجوزات (`v0.2.0-beta.9` · Issue `#3`) ✅
- **ما تم تنفيذه:**
  - **واجهة النادل اللمسية وصفحة تعديل الطلبات المستقلة (`WaiterFloorView.tsx`, `WaiterOrderEditorView.tsx`, `ops.css`, `pos_repo.rs`, `pos.rs`):**
    - نقل أزرار الإجراءات مباشرة داخل بطاقة كل طاولة (طلب جديد، حجز، تعديل الطلب، استلام من الباريستا، تم التسليم للعميل · للكاشير، تفاصيل، تحرير الطاولة، وصول العميل الآن/إلغاء الحجز) لتجربة لمسية متكاملة على التابلت والهاتف بدون درج جانبي.
    - استبدال نافذة الإضافة المنبثقة بصفحة مستقلة كاملة تدعم إنشاء الطلب وتعديل الطلب بالكامل (`POST /api/v1/pos/orders/{id}/edit`) مع تغيير الطاولة (باستثناء المحجوزة)، اختيار الأحجام، الكميات، وملاحظات خاصة لكل صنف وللطلب ككل مع تسوية ذرية لفروق المخزون.
  - **تسمية دور الباريستا وقصر شاشته على القراءة فقط (`KitchenDisplayView.tsx`, `CashierPosView.tsx`, `ops.rs`, `enums.rs`, `ops_repo.rs`):**
    - تعديل المسمى الظاهر للدور من موظف/مطبخ إلى **باريستا** (`Barista`) في الواجهة دون تغيير قيمة قاعدة البيانات `'employee'`.
    - جعل شاشة الباريستا للقراءة والمراقبة فقط (`403 Forbidden` لأي محاولة تغيير حالة من الباريستا)، وعرض طلبات `pending`/`preparing` فقط حتى يقوم النادل أو الكاشير بعمل **استلام من الباريستا** (`ready`)، ثم يسلم النادل الطلب للعميل ويرسل الفاتورة للكاشير (`delivered`).
  - **ضبط قيود الحجوزات والوصول المبكر (`ops_repo.rs`, `pos_repo.rs`, `ops.rs`, `WaiterFloorView.tsx`):**
    - منع إضافة أو إرسال طلب على طاولة `reserved` (`409 Conflict` وإخفاء زر الطلب) حتى وصول العميل وضغط **وصول العميل (تجهيز الطاولة)** في أي وقت ولو قبل موعد الحجز (`completed` → `occupied`).
    - تصفية جدول الحجوزات لإظهار الحجوزات النشطة المتاحة فقط (`active_only=true`)، ومنع حجز أي طاولة `occupied` أو `reserved` (`409 Conflict` وتصفية نافذة الحجز المدمج للطاولات المتاحة فقط).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47702411224`: نجحت جميع الوظائف الثلاث (`Frontend` في 15ث، `Tauri v2 Desktop Check (Windows)` في 2د26ث، `Rust Workspace + PostgreSQL Tests` شاملة `clippy` واختبارات التكامل في `stage4_ops_kds_integration` و`stage10_parity_integration` و`cargo fmt` في 2د42ث).
  - `Release Build (Alpha / Beta / Stable)` Run `47702735614` للوسم `v0.2.0-beta.9`: نجح (`20m37s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.8 → v0.2.0-beta.9`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.9`:
    - `Injezly-Cafe-delta-0.2.0-beta.8-to-0.2.0-beta.9.injzpatch` (**2.15 MB** / `2,258,475` بايت)
    - `Injezly-Cafe-0.2.0-beta.9-app-files.zip` (**13.09 MB** / `13,726,537` بايت)
    - `Injezly-Cafe-0.2.0-beta.9-Windows-x64-Setup.exe` (**47.76 MB** / `50,077,577` بايت)
    - `update-manifest.json` (`3,653` بايت) و`SHA256SUMS.txt` (`435` بايت)
- **أين توقفنا:**
  - التذكرة `#3` مغلقة بالإصدار `v0.2.0-beta.9`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.

### استكمال التطابق الوظيفي وترقيم الجداول وفصل صلاحية التحصيل (`v0.2.0-beta.8` · Issue `#2`) ✅
- **ما تم تنفيذه:**
  - **تقييد تحصيل طلبات الطاولات وإلغاء الفواتير (`pos_repo.rs`, `pos.rs`, `CashierPosView.tsx`, `RoleWorkspacePage.tsx`):**
    - قصر تحصيل الفواتير (`POST /api/v1/pos/orders/{id}/pay`) على حساب **الكاشير فقط** (`403 Forbidden` للمالك ومدير الفرع)، مع إتاحة عرض التفاصيل والفواتير بوضع قراءة فقط (`readOnly`) للمالك ومدير الفرع.
    - اعتماد المدير للخصومات وإلغاء الفواتير من شاشة الكاشير عبر `POST /api/v1/pos/verify-manager` و`POST /api/v1/pos/invoices/{id}/cancel`، وبحث عملاء التوصيل التلقائي (`GET /api/v1/pos/customers/search`)، وفلاتر الطلبات والفواتير وتصدير CSV.
  - **ترقيم الجداول الشامل (`DataTable.tsx`, `base.css`):**
    - إضافة Pagination (`10 / 25 / 50` صف/صفحة) مع دعم RTL/LTR وإعادة الضبط التلقائي عند التصفية على مستوى النظام بالكامل مع الحفاظ على إصلاح محاذاة الأعمدة الرقمية `.ids-table-num-col`.
  - **صلاحيات مدير الفرع والنادل والمطبخ والمالك (`manager_repo.rs`, `ops_repo.rs`, `owner_repo.rs`, `auth_repo.rs`):**
    - **مدير الفرع:** تقارير الفرع المالية وتصدير CSV، إدارة الطاولات CRUD، وإنشاء وتعديل وتسعير المنتجات بالفرع.
    - **النادل والمطبخ:** تعديل كميات الأصناف مباشرة، استعادة الطلب الملغي خلال 30 دقيقة، حجز عدة طاولات مدمج مع تنبيه الحجوزات القادمة خلال ساعة، وتفعيل وضع ملء الشاشة والساعة والتنبيه الصوتي Web Audio وتحديث جاهزية كل صنف في `KDS`.
    - **المالك والملف الشخصي الموحد:** نافذة تفاصيل الفرع، رفع شعار المقهى (`<= 300KB`) بحجمه (`small`/`medium`/`large`) ورابط `QR` المرسوم كـ SVG في الفواتير، وصفحة الملف الشخصي وتغيير كلمة المرور لجميع الأدوار الخمسة.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47692844460`: نجحت جميع الوظائف الثلاث (`Frontend` في 13ث، `Tauri v2 Desktop Check (Windows)` في 3د1ث، `Rust Workspace + PostgreSQL Tests` شاملة `clippy` واختبارات التكامل الجديدة `stage10_parity_integration` و`cargo fmt` في 4د24ث).
  - `Release Build (Alpha / Beta / Stable)` Run `47693324957` للوسم `v0.2.0-beta.8`: نجح (`23m19s`) مع توليد والتحقق من ملف الفرق الثنائي `v0.2.0-beta.7 → v0.2.0-beta.8`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.8`:
    - `Injezly-Cafe-delta-0.2.0-beta.7-to-0.2.0-beta.8.injzpatch` (**2.77 MB** / `2,909,792` بايت)
    - `Injezly-Cafe-0.2.0-beta.8-app-files.zip` (**13.05 MB** / `13,681,085` بايت)
    - `Injezly-Cafe-0.2.0-beta.8-Windows-x64-Setup.exe` (**47.74 MB** / `50,058,632` بايت)
    - `update-manifest.json` (`3,631` بايت) و`SHA256SUMS.txt` (`435` بايت)
- **أين توقفنا:**
  - التذكرة `#2` مغلقة بالإصدار `v0.2.0-beta.8`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.


### إدارة طلبات الطاولات والتحرير للكاشير وفصل الأدوار (`v0.2.0-beta.7` · Issue `#1`) ✅
- **ما تم تنفيذه:**
  - **توسيع آلة الحالات ومسارات الطلبات في الخادم (`cafe-domain`, `cafe-db`, `cafe-api`):**
    - السماح بتحويل الطلب مباشرة من `pending`/`preparing`/`ready` إلى `delivered` عبر `TransitionOrderStatusInput` مع اختيار الكاشير وخيار `release_table: true` لتحرير الطاولة فور إرسال الفاتورة للكاشير، دون إغلاق الفاتورة غير المدفوعة.
    - إضافة مسارات عرض تفاصيل طلب الطاولة (`GET /api/v1/pos/orders/{id}`), وإضافة أصناف للطلب القائم (`POST /api/v1/pos/orders/{id}/items`), وحذف صنف مع استرجاع المخزون (`POST /api/v1/pos/orders/{id}/items/{item_id}/remove`), وقائمة الكاشير بالفرع (`GET /api/v1/floor/cashiers`)، وتمكين النادل من إلغاء الطلب وتحرير الطاولة.
  - **تحديث واجهة النادل والكاشير وفصل الأدوار (`WaiterFloorView.tsx`, `CashierPosView.tsx`, `RoleWorkspacePage.tsx`):**
    - عرض جدول أصناف طلب الطاولة بالكامل داخل لوحة تفاصيل الطاولة وتبويب **الطلبات** الجديد للنادل، مع إضافة أصناف للطلب الحالي، وحذف صنف، وإرسال الفاتورة للكاشير مع تحرير الطاولة بضغطة واحدة.
    - إظهار قائمة فواتير الطاولات المسلّمة والمفتوحة في أعلى شاشة الكاشير للتحصيل الفوري.
    - فصل شاشات كل دور (`Owner`, `Branch Manager`, `Cashier`, `Waiter`, `Kitchen`) لتطابق تقسيمة `injezly_cafe`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47665481609`: نجحت جميع الوظائف الثلاث (`Frontend` في 22ث، `Tauri v2 Desktop Check (Windows)` في 2د30ث، `Rust Workspace + PostgreSQL Tests` شاملة `clippy` واختبارات `stage4_ops_kds_integration` الجديدة و`cargo fmt` في 2د39ث).
  - `Release Build (Alpha / Beta / Stable)` Run `47665794369` للوسم `v0.2.0-beta.7`: نجح (`16m31s`) مع التحقق التلقائي من ملف الفرق الثنائي `v0.2.0-beta.6 → v0.2.0-beta.7`، ونُشر على `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.7`:
    - `Injezly-Cafe-delta-0.2.0-beta.6-to-0.2.0-beta.7.injzpatch` (**2.37 MB** / `2,488,383` بايت — 4 ملفات معدّلة)
    - `Injezly-Cafe-0.2.0-beta.7-app-files.zip` (**12.59 MB** / `13,205,676` بايت)
    - `Injezly-Cafe-0.2.0-beta.7-Windows-x64-Setup.exe` (**47.54 MB** / `49,845,153` بايت)
    - `update-manifest.json` (`3,665` بايت) و`SHA256SUMS.txt` (`435` بايت)
- **أين توقفنا:**
  - التذكرة `#1` مغلقة بالإصدار `v0.2.0-beta.7`، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.


### حوكمة المشروع والدستور الهندسي للمطورين ونماذج الذكاء الاصطناعي ✅
- **ما تم إضافته:**
  - [AGENTS.md](../AGENTS.md) و[CLAUDE.md](../CLAUDE.md) و[.github/copilot-instructions.md](../.github/copilot-instructions.md): دستور العمل الموحد لأي مطوّر أو نموذج ذكاء اصطناعي (الخطوط الحمراء، دورة العمل من 8 خطوات من التحليل وتذكرة GitHub إلى `CI` ثم `Beta` أولاً ثم `Stable`).
  - [ENGINEERING_CONSTITUTION.md](ENGINEERING_CONSTITUTION.md): الدليل الهندسي الشامل (المعمارية، بوابات الجودة والأمان، الدروس التقنية في Windows PG16 وSQLx وIIDS، وبروتوكول نماذج الذكاء الاصطناعي).
  - [UPDATES_AND_RELEASES.md](UPDATES_AND_RELEASES.md): شرح نظام التحديثات التفاضلي الثلاثي (`Binary Delta .injzpatch` + `AppFileDiff app-files.zip` + `Setup.exe` الكامل)، قاعدة `Beta-First Always` حتى بعد وجود `Stable`، وقائمة الـ 18 ملفاً لتحديث الإصدارات.
  - قوالب GitHub Issues: [bug_report.md](../.github/ISSUE_TEMPLATE/bug_report.md) و[feature_request.md](../.github/ISSUE_TEMPLATE/feature_request.md).

### المرحلة 9 — أول تحديث تفاضلي ثنائي حي + إصلاح محاذاة الجداول (`v0.2.0-beta.6`) ✅
- **ما تم تنفيذه:**
  - **إصلاح جذري لمحاذاة الأعمدة الرقمية والخطوط السفلية في الجداول (`DataTable.tsx` و`base.css`):**
    - إزالة وضع الصنف `.ids-num` (`display: inline-block`) مباشرة على عنصر `<td>` لأنه كان يُقلّص ارتفاع الخلية عن باقي صف الجدول ويسبب عدم انتظام الخط السفلي (`border-bottom`) ومحاذاة الأرقام.
    - الإبقاء على `<td>` و`<th>` كخلايا جدول نظامية (`display: table-cell; vertical-align: middle`) عبر الصنف `.ids-table-num-col` مع تغليف المحتوى الرقمي داخلياً بـ `<span className="ids-num">` (مع قاعدة أمان CSS تمنع أي خلية جدول من أخذ `inline-block`).
  - **تنظيم عمود الأصناف في الفئات المركزية (`OwnerWorkspaceView.tsx`):**
    - عرض عدد الأصناف في `categoryCols` باستخدام `<Badge tone={c.product_count > 0 ? 'neutral' : 'warn'} mono>` متسق بصرياً مع أعمدة نطاق الفروع والحالة.
  - **رفع الإصدار إلى `0.2.0-beta.6`:** عبر حزمة Rust وTauri والواجهة والمُثبّت والاختبارات.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47598586019`: نجحت جميع الوظائف الثلاث (`Frontend` في 13ث، `Tauri v2 Desktop Check (Windows)` في 2د35ث، `Rust Workspace + PostgreSQL Tests` في 2د57ث شاملة `clippy` و`cargo test` و`cargo fmt`).
  - `Release Build (Alpha / Beta / Stable)` Run `47598874628` للوسم `v0.2.0-beta.6`: نجح (`19m14s`) وتم توليد والتحقق من أول ملف فرق ثنائي تلقائي `v0.2.0-beta.5 → v0.2.0-beta.6` عبر `cafe-patchgen verify`، ونُشر على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.6` مع المخرجات التالية:
    - `Injezly-Cafe-delta-0.2.0-beta.5-to-0.2.0-beta.6.injzpatch` (**1.08 MB** / `1,136,546` بايت فقط — 5 ملفات معدّلة، تقليص ~97.7% مقارنة بالمُثبّت الكامل!)
    - `Injezly-Cafe-0.2.0-beta.6-app-files.zip` (**12.55 MB** / `13,161,338` بايت)
    - `Injezly-Cafe-0.2.0-beta.6-Windows-x64-Setup.exe` (**47.51 MB** / `49,822,422` بايت — المُثبّت الشامل الكامل للأجهزة الجديدة)
    - `update-manifest.json` (`3,705` بايت) و`SHA256SUMS.txt` (`435` بايت)
- **أين توقفنا:**
  - جاهز لاختبار الترقية الحية مباشرة من داخل التطبيق المثبّت (`v0.2.0-beta.5` → `v0.2.0-beta.6`)، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.


### المرحلة 9 — نظام التحديثات التفاضلي الذكي (`v0.2.0-beta.5`) ✅
- **ما تم تنفيذه:**
  - **مكتبة وأداة التحديث التفاضلي (`crates/cafe-updater` + `cafe-patchgen` CLI):**
    - محرك فروقات ثنائية حقيقي باستخدام `qbsdiff = "1.4"` داخل صيغة الحزمة `INJZPATCH1` (`.injzpatch`) يرسل فقط التعديلات الثنائية داخل الملفات المتغيرة (0 بايت للملفات غير المتغيرة، وبدون المساس أبداً بـ `pgsql/` أو `pgdata/` أو `.env` أو `unins000.*`).
    - آلية بديلة تلقائية (`AppFileDiff`) عبر حزمة التطبيق المصغرة `app-files.zip` التي تتحقق من `SHA-256` لكل ملف وتستخرج الملفات المختلفة فقط (مثلاً عند القفز عبر عدة إصدارات أو الانتقال من `Beta` إلى `Stable`).
    - محلل إصدارات (`semver`) مزدوج القنوات (`beta` و`stable`) مع اكتشاف تلقائي لجاهزية الانتقال من `Beta` إلى `Stable` (`stable_migration_available`) بضغطة واحدة.
    - دعم مصادر متعددة: GitHub Releases (العامة أو الخاصة عبر رمز قراءة اختياري)، أو رابط HTTPS مخصص، أو استيراد حزمة محلية بدون إنترنت (`.injzpatch` / `app-files.zip`).
  - **مسارات المالك وواجهة إدارة التحديثات والترقية الآمنة (`crates/cafe-api/src/updater.rs`، `main.rs`، `UpdatesWorkspaceView.tsx`، `apply-update.ps1`):**
    - 6 مسارات تحت `/api/v1/owner/updates/*` محمية بدور `Owner` لإدارة القناة، الفحص، التحميل الموثّق، الاستيراد المحلي، والتطبيق مع إعادة التشغيل النظيف لخادم Axum وPostgreSQL.
    - أداة التطبيق [apply-update.ps1](file:///c:/xampp/htdocs/injezly_cafe_rust/installer/scripts/apply-update.ps1) تنشئ نسخة تراجع (`rollback`) تلقائية قبل استبدال الملفات المتغيرة فقط وتعيد تشغيل التطبيق بسلام في جلسة المستخدم العادية.
  - **ترقية خط إصدار GitHub Actions (`.github/workflows/release.yml`):**
    - بناء `cafe-patchgen` وإنتاج ونشر 4 مخرجات مع كل إصدار: `Setup.exe` الكامل، `app-files.zip` المصغر، حزم الفروقات الثنائية `*.injzpatch` (ابتداءً من الإصدار القادم مقارنة بـ `beta.5` وما يليه)، `update-manifest.json`، و`SHA256SUMS.txt`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47592508404`: نجحت جميع الوظائف الثلاث (`Frontend` في 18ث، `Tauri v2 Desktop Check (Windows)` في 2د35ث، `Rust Workspace + PostgreSQL Tests` في 3د37ث شاملة `clippy` واختبارات وحدة `cafe-updater` واختبار التكامل `stage9_updater_integration` و`cargo fmt`).
  - `Release Build (Alpha / Beta / Stable)` Run `47592867218` للوسم `v0.2.0-beta.5`: نجح (`25m56s`) مع اجتياز اختبار الدخان الكامل (`PG16 scram-sha-256 + migrations + /api/v1/health database=connected + version=0.2.0-beta.5`، حجم الحزمة قبل الضغط `101.16 MB`)، ونُشر على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.5` مع المخرجات التالية:
    - `Injezly-Cafe-0.2.0-beta.5-Windows-x64-Setup.exe` (**47.52 MB** — المُثبّت الشامل الكامل للأجهزة الجديدة)
    - `Injezly-Cafe-0.2.0-beta.5-app-files.zip` (**12.55 MB** — حزمة التطبيق فقط دون قاعدة البيانات أو المتطلبات)
    - `update-manifest.json` (**3.35 KB** — فهرس التحديثات وبصمات SHA-256 والملفات)
    - `SHA256SUMS.txt`
- **أين توقفنا:**
  - اكتمل إطلاق `v0.2.0-beta.5` بنظام التحديثات التفاضلي بالكامل ومُثبّت Setup الكامل، مع تطابق تام بين [injezly_cafe_rust](file:///c:/xampp/htdocs/injezly_cafe_rust) و`origin/main`.


### المرحلة 8 — تحديث التثبيت السريع الخالي من التعليق (`v0.2.0-beta.4`) ✅
- **المشكلة المرصودة في `v0.2.0-beta.3`:**
  - علقت شاشة Inno Setup عند `Initializing local PostgreSQL 16 database...` لأن استدعاء `init-db.ps1` استخدم `*>> $setupLog` مع `pg_ctl.exe` داخل Windows PowerShell 5.1 مما أدى لانتظار إغلاق مقبض الأنبوب الموروث من `postgres.exe`.
- **ما تم إصلاحه في `v0.2.0-beta.4`:**
  - **مُثبّت Inno Setup خالي من التعليق (`installer/injezly-cafe.iss`):**
    - إزالة استدعاء PowerShell الحاجز من خطوات التثبيت، والاكتفاء بتثبيت الملفات و`vc_redist.x64.exe` و`WebView2` وتصريح الجدار الناري (`TCP/8080`) وإطلاق `InjezlyCafe.exe` مباشرة حيث يتولى `embedded_pg.rs` (بدون أنابيب `.output()`) تهيئة العنقود وتشغيل PostgreSQL 16 على المنفذ الآمن (`15432`) وتمرير الترحيلات خلال ثوانٍ معدودة.
  - **تحديث [init-db.ps1](file:///c:/xampp/htdocs/injezly_cafe_rust/installer/scripts/init-db.ps1):**
    - استبدال `*>> $setupLog` لعملية `pg_ctl.exe` بـ `Start-Process` موجّهة إلى ملفات منفصلة (`pg_ctl.out.log` / `pg_ctl.err.log`) لضمان عدم حدوث أي تعليق حتى عند التشغيل اليدوي.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47584455907`: نجحت جميع الوظائف الثلاث (`Frontend` في 18ث، `Tauri v2 Desktop Check (Windows)` في 1د16ث، `Rust Workspace + PostgreSQL Tests` في 2د25ث شاملة `clippy` والاختبارات و`cargo fmt`).
  - `Release Build (Alpha / Beta / Stable)` Run `47584701760` للوسم `v0.2.0-beta.4`: نجح (`24m19s`) مع اجتياز اختبار الدخان الكامل (`PG16 scram-sha-256 + migrations + /api/v1/health database=connected + version=0.2.0-beta.4`، حجم الحزمة قبل الضغط `97.61 MB`)، ونُشر على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.4` مع المخرجات التالية:
    - `Injezly-Cafe-0.2.0-beta.4-Windows-x64-Setup.exe` (**46.96 MB**)
    - `SHA256SUMS.txt`
- **أين توقفنا:**
  - تم إصلاح تعليق شاشة التثبيت بالكامل مع الإغلاق النظيف والإزالة الشاملة ونشر `v0.2.0-beta.4` بمزامنة تامة بين المستودع المحلي و`origin/main`.


### المرحلة 8 — تحديث التثبيت الشامل والإغلاق النظيف (`v0.2.0-beta.3`) ✅
- **المشكلة المرصودة في `v0.2.0-beta.2`:**
  - نجح تثبيت `vc_redist.x64.exe` وتهيئة العنقود داخل `C:\ProgramData\InjezlyCafe`، لكن PostgreSQL فشل على بعض أجهزة Windows 10/11 بسبب وقوع المنفذ الافتراضي `54329` ضمن نطاق المنافذ المحجوزة لـ Hyper-V / WinNAT (`49152–65535`) مما يسبب `could not create listen socket for "127.0.0.1" / FATAL: could not create any TCP/IP sockets`.
- **ما تم إصلاحه في `v0.2.0-beta.3`:**
  - **منافذ آمنة وفحص ديناميكي قبل التشغيل (`crates/cafe-desktop/src/embedded_pg.rs` و`init-db.ps1`):**
    - نقل المنفذ الافتراضي إلى `15432` خارج نطاق الحجز (`49152–65535`) مع فحص `TcpListener::bind` لقائمة منافذ آمنة (`15432..15435, 25432, 25433, 35432`) وتحديث ملف `.env` تلقائياً بالمنفذ الفعلي (متوافق أيضاً مع الترقية من `beta.2`).
  - **الإغلاق التام عند الضغط على زر `X` (`crates/cafe-desktop/src/main.rs` و`embedded_pg.rs`):**
    - ربط حدث `WindowEvent::CloseRequested` و`RunEvent::Exit` بدالة إغلاق موحدة تُوقف خادم Axum الفعلي على المنفذ `8080` (`with_graceful_shutdown`) وتُوقف PostgreSQL عبر `pg_ctl -m fast -w -t 10 stop` مع إنهاء شجرة PID بـ `taskkill /F /T` عند الحاجة ثم إنهاء العملية بالكامل (`std::process::exit(0)`).
  - **إلغاء تثبيت شامل ونظيف (`installer/injezly-cafe.iss` و`stop-db.ps1`):**
    - إيقاف جميع عمليات التطبيق و`postgres.exe` المدمج قبل الإزالة، وحذف قاعدة جدار الحماية (`[UninstallRun]`)، ومسح مجلد التثبيت وجميع مجلدات البيانات والسجلات والنسخ الاحتياطية وذاكرة `WebView2` (`{commonappdata}\InjezlyCafe`, `{localappdata}\InjezlyCafe`, `{localappdata}\com.injezly.cafe`, `C:\InjezlyCafeData`, `{app}`) via `[UninstallDelete]`.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47580755922`: نجحت جميع الوظائف الثلاث (`Frontend` في 13ث، `Tauri v2 Desktop Check (Windows)` في 1د36ث، `Rust Workspace + PostgreSQL Tests` في 2د11ث شاملة `clippy` والاختبارات و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `47581002045` للوسم `v0.2.0-beta.3`: نجح (`23m41s`) مع اجتياز اختبار الدخان الكامل (`PG16 scram-sha-256 + migrations + /api/v1/health database=connected + version=0.2.0-beta.3` على منفذ الاختبار `15539`، حجم الحزمة قبل الضغط `97.61 MB` منها `65.18 MB` لـ PostgreSQL 16)، ونُشر على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.3` مع المخرجات التالية:
    - `Injezly-Cafe-0.2.0-beta.3-Windows-x64-Setup.exe` (**46.95 MB**)
    - `SHA256SUMS.txt`
- **أين توقفنا:**
  - اكتمل إصلاح منفذ PostgreSQL والإغلاق النظيف وإلغاء التثبيت الشامل ونشر `v0.2.0-beta.3` مع تطابق تام بين المجلد المحلي و`origin/main`.


### المرحلة 8 — تحديث التثبيت الشامل (`v0.2.0-beta.2`) ✅
- **المشكلة المرصودة في `v0.2.0-beta.1` على جهاز جديد:**
  - نجح اتصال الواجهة بخادم Rust (`CORS` محمول بالكامل)، لكن `/api/v1/health` أعاد `database: "unconfigured"` (`DB_OFF`) على الأجهزة الجديدة بسبب: غياب الحزمة الكاملة لـ `Microsoft Visual C++ 2015–2022 Redistributable (x64)` اللازمة لثنائيات PostgreSQL 16، وكتابة `pgdata` تحت `%LOCALAPPDATA%` (يتعطل مع أسماء مستخدمي ويندوز العربية أو الصلاحيات المرتفعة)، واعتماد `pg_ctl start` مع `.output()` تحت تطبيق GUI مما يسبب تعليق أو فشل أنابيب الإخراج، وغياب سجل تشخيصي واضح.
- **ما تم إصلاحه في `v0.2.0-beta.2`:**
  - **تضمين المتطلبات الكاملة في مُثبّت `Inno Setup 6` (`installer/injezly-cafe.iss` و`installer/prepare-bundle.ps1`):**
    - ترقية المُثبّت إلى `PrivilegesRequired=admin` لتثبيت `vc_redist.x64.exe` و`MicrosoftEdgeWebview2Setup.exe` تلقائياً بصمت عند الحاجة، وفتح منفذ `TCP/8080` في جدار حماية Windows لعمل أجهزة الشبكة المحلية تلقائياً.
    - إنشاء مجلد بيانات ASCII موحّد `C:\ProgramData\InjezlyCafe` بصلاحيات `users-full` (`[Dirs] Permissions: users-full`)، وتهيئة عنقود PostgreSQL 16 مسبقاً أثناء التثبيت عبر [init-db.ps1](file:///c:/xampp/htdocs/injezly_cafe_rust/installer/scripts/init-db.ps1) بصلاحية المستخدم العادي (`runasoriginaluser`) ثم تشغيل التطبيق مباشرة بدون خطوات يدوية.
  - **تحصين الإقلاع التلقائي لـ PostgreSQL 16 (`crates/cafe-desktop/src/embedded_pg.rs` و`main.rs`):**
    - تشغيل `pg_ctl.exe -w -t 25 start` مع توجيه الإخراج إلى ملفات `pg_ctl.log` و`pg.log` (لتوافق تام مع `CreateRestrictedToken` لحسابات المسؤول في Windows وبدون أنابيب `.output()` المعرّضة للتعليق).
    - كتابة سجل تشخيصي دائم إلى `C:\ProgramData\InjezlyCafe\boot.log`، مع عرض أي خطأ قاعدة بيانات مباشرة في `/api/v1/health` (`database_error`) وشاشة [ConnectionStatusPage.tsx](file:///c:/xampp/htdocs/injezly_cafe_rust/web/src/pages/ConnectionStatusPage.tsx)، وزيادة محاولات التمهيد وإعادة الاتصال.
  - **اختبار دخان متكامل على Windows في خط البناء (`prepare-bundle.ps1`):**
    - التحقق الآلي من `initdb.exe` (`scram-sha-256`) -> `pg_ctl.exe start` -> `createdb` -> `psql SELECT 1` -> تشغيل `cafe-server.exe` الفعلي مع تطبيق الترحيلات والربط على `/api/v1/health` (`database == "connected"`) وتفعيل التطوير التلقائي (`/api/v1/system/activation`).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47575229586`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)` في 17ث، `Tauri v2 Desktop Check (Windows)` في 1د37ث، `Rust Workspace + PostgreSQL Tests` في 2د14ث شاملة `clippy` وجميع الاختبارات و`cargo fmt --all -- --check`).
  - `Release Build (Alpha / Beta / Stable)` Run `47575489255` للوسم `v0.2.0-beta.2`: نجح (`22m50s`) مع اجتياز اختبار الدخان الكامل (`PG16 scram-sha-256 + migrations + /api/v1/health database=connected + version=0.2.0-beta.2`، حجم الحزمة قبل الضغط `97.56 MB` منها `65.18 MB` لـ PostgreSQL 16)، ونُشر على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.2` مع المخرجات التالية:
    - `Injezly-Cafe-0.2.0-beta.2-Windows-x64-Setup.exe` (**46.93 MB** — شامل التطبيق وخادم LAN وPostgreSQL 16 و`VC++ Redistributable x64` و`WebView2`)
    - `SHA256SUMS.txt` (بصمة التحقق `SHA-256`)
- **أين توقفنا:**
  - تم إغلاق خطأ التشغيل على الأجهزة الجديدة ونشر `v0.2.0-beta.2` بمثبّت شامل جاهز للعمل فور التثبيت بنقرة واحدة مع تطابق تام بين المستودع المحلي و`origin/main`.


### المرحلة 8 (`v0.2.0-beta.1`) — تثبيت Beta، PostgreSQL المدمج، ومُثبّت Inno Setup الشامل ✅
- **ما تم تنفيذه:**
  - **إصلاح اتصال سطح المكتب `cafe-desktop.exe` (`CORS` + إعادة المحاولة عند الإقلاع):**
    - تحديث طبقة `CorsLayer` في [lib.rs](file:///c:/xampp/htdocs/injezly_cafe_rust/crates/cafe-api/src/lib.rs) لتمرير الأصل الفعلي للطلب (`AllowOrigin::mirror_request()`) مع `allow_credentials(true)` لحل رفض WebView2 لـ `http://tauri.localhost` مع `credentials: 'include'`.
    - إضافة إعادة محاولة إقلاع تلقائية (`auth.tsx`) وتحسين رسالة التمهيد (`ConnectionStatusPage.tsx`) حتى لا تظهر شاشة `OFFLINE` أثناء تهيئة قاعدة البيانات عند التشغيل الأول.
  - **تشغيل PostgreSQL 16 المدمج تلقائياً (`crates/cafe-desktop/src/embedded_pg.rs`):**
    - إدارة ذاتية صامتة (`CREATE_NO_WINDOW`) لتهيئة وتشغيل PostgreSQL 16 المرفق على المنفذ المعزول `54329` وإنشاء قاعدة `injezly_cafe` وملف `.env` وإيقافه بأمان عند إغلاق التطبيق.
  - **التوافق البصري واختبارات Beta (`stage8_beta_hardening_integration.rs`):**
    - تحسين استجابة الشاشات لمقاسات `1440×1000` و`1366×768` و`1024×768` (`base.css` و`pos.css`).
    - اختبارات تكامل شاملة للتحقق من `CORS` لـ `tauri.localhost`، ومنع ازدواج الدفع المتزامن، ومنع تجاوز المخزون بالتزامن، ودقة الضرائب والرسوم العشرية، وعزل الفروع، وإبطال الجلسات الفوري.
  - **حزمة التثبيت الشاملة والصغيرة (`installer/` و`.github/workflows/release.yml`):**
    - بناء مُثبّت `Inno Setup 6` بضغط `LZMA2/ultra64` يُثبّت ملفات التطبيق بشكل طبيعي مع حزمة PostgreSQL 16 المُرَشَّقة، ومكتبات `MSVC Runtime`، وفحص/تثبيت `WebView2` تلقائياً، واختبار دخان حي لقاعدة البيانات داخل خط البناء.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47569373295`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`28` اختبار وحدة وتكامل `28 passed; 0 failed` بما فيها `stage8_beta_hardening_integration` و`cors_mirrors_tauri_origin_with_credentials` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build (Alpha / Beta / Stable)` Run `47569636693` للوسم `v0.2.0-beta.1`: نجح (`17m17s`) مع اجتياز اختبار الدخان الحي لحزمة PostgreSQL 16 المُرَشَّقة (`64.53 MB`، الحزمة الكاملة قبل الضغط `96.25 MB`)، ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.2.0-beta.1` مع المخرجات التالية:
    - `Injezly-Cafe-0.2.0-beta.1-Windows-x64-Setup.exe` (**24.16 MB** — مُثبّت Inno Setup 6 شامل بضغط `LZMA2/ultra64`)
    - `SHA256SUMS.txt` (بصمة التحقق `SHA-256`)
- **أين توقفنا:**
  - اكتملت المرحلة 8 وبات متاحاً للمرة الأولى مُثبّت واحد صغير الحجم (`24.16 MB`) يثبّت ملفات التطبيق بشكل طبيعي مع قاعدة PostgreSQL 16 ومكتبات MSVC وفحص WebView2، مع تطابق تام بين النسخة المحلية والمستودع الخاص على الوسم `v0.2.0-beta.1`.
- **الخطوة القادمة (`v0.2.0-beta.x`):**
  - بدء المرحلة 9 لاختبار الإصدار التجريبي وإضافة أي تحسينات أو ميزات جديدة مطلوبة قبل الإصدار النهائي `v1.0.0`.

### المرحلة 7 (`v0.1.0-alpha.7`) — محرك الطباعة الحرارية ESC/POS وتغليف Tauri v2 Master Node ✅
- **ما تم تنفيذه:**
  - **وحدة الطباعة الحرارية الأصلية (`crates/cafe-printer`):**
    - منشئ أوامر `ESC/POS` (`escpos.rs`) لعرضي ورق `80mm` (48 عموداً) و`58mm` (32 عموداً)، مع المحاذاة والخط العريض والحجم المضاعف ورموز `QR Code` (`GS ( k`) والقص الجزئي (`GS V`) ونبضة فتح درج النقدية (`ESC p`).
    - قوالب إيصالات الفواتير وتذاكر المطبخ المجمعة حسب الفئة وإيصالات المعايرة (`templates.rs`).
    - طبقة النقل الأصلية (`transport.rs`) لدعم طابعات الشبكة `TCP/9100`، وطابعات ويندوز `Windows Print Spooler (winspool.drv RAW)` بدون `QZ Tray`، ومنافذ الأجهزة الخام `RawDevice`، ووضع المعاينة `PreviewOnly` مع اكتشاف طابعات النظام وعناوين `LAN IPv4`.
  - **مخطط ومستودع الطابعات (`0002_printers_and_print_jobs.sql` و`crates/cafe-db/src/printer_repo.rs`):**
    - جدول `printers` (إعدادات طابعة لكل فرع ودور وبروتوكول) وجدول `print_jobs` (سجل تدقيق المهام وحالة الإرسال والأخطاء)، مع الدالة `get_kds_ticket_by_order_id` في `ops_repo.rs`.
  - **مسارات API وتغليف Tauri v2 (`crates/cafe-api/src/printing.rs` و`crates/cafe-desktop`):**
    - إضافة 11 مساراً تحت `/api/v1`: `/system/node-info` و`/printers/*` و`/print/receipt/{invoice_id}` و`/print/kitchen/{order_id}` و`/print/cash-drawer` محمية بصلاحيات الأدوار وعزل الفروع وبث WebSocket (`printers_updated` و`print_job_created`).
    - ترقية `cafe-desktop` بمجلد البيانات الدائم (`%LOCALAPPDATA%\InjezlyCafe\backups`) وإعدادات `NSIS` وأوامر `Tauri IPC` (`desktop_node_info`, `list_system_printers`, `dispatch_raw_escpos_bytes`).
  - **واجهة Industrial Pro للطباعة وإعدادات الطابعات (`web/src/pages/PrintersWorkspaceView.tsx` و`CashierPosView.tsx` و`KitchenDisplayView.tsx`):**
    - شاشة الطابعات وتشخيص العقدة الرئيسية، واكتشاف طابعات النظام، ومعاينة الإيصالات الحرارية، ودمج أزرار **الطباعة الحرارية ESC/POS** و**فتح الدرج** في الكاشير والمطبخ.
  - **اختبارات التكامل (`crates/cafe-api/tests/stage7_printer_escpos_integration.rs`):**
    - محاكي طابعة `TCP` للتحقق من بايتات `ESC/POS` الفعلية للفواتير، والاختبار، وفتح الدرج، وتذاكر المطبخ، وعزل الفروع على PostgreSQL 16.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47541321984`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`26` اختبار وحدة وتكامل `26 passed; 0 failed` بما فيها `cafe-printer` و`stage7_printer_escpos_integration` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build (Alpha / Beta / Stable)` Run `47541684837` للوسم `v0.1.0-alpha.7`: نجح (`21m25s`) ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.7` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.7_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (تنفيذي سطح المكتب لنظام Windows)
    - `cafe-server.exe` (خادم الشبكة المحلية Rust + PostgreSQL)
- **أين توقفنا:**
  - اكتملت المرحلة 7 وتم إغلاق كامل مرحلة **Alpha (`v0.1.0-alpha.0` → `v0.1.0-alpha.7`)** مع اجتياز `26 passed; 0 failed` وتطابق النسخة المحلية تماماً مع المستودع الخاص على الوسم `v0.1.0-alpha.7`.
- **الخطوة القادمة (`v0.2.0-beta.1`):**
  - إغلاق مرحلة `Alpha` بالكامل والانتقال إلى المرحلة 8 (`Beta Phase`): اختبارات التحمل والتزامن والأمان وتوافق الشاشات وتجربة التشغيل الشاملة.

### المرحلة 6 (`v0.1.0-alpha.6`) — لوحة المالك، التقارير المالية، والنسخ الاحتياطي المشفر ✅
- **ما تم تنفيذه:**
  - **وحدة تشفير النسخ الاحتياطي (`crates/cafe-security/src/backup.rs`):**
    - تشفير لقطات النسخ الاحتياطي بـ `AES-256-GCM` مع رقم عشوائي (`Nonce` 12-byte) لكل ملف وترويسة `INJZBK01`، مع التحقق في الزمن الثابت من بصمة `SHA-256` (`verify_sha256_constant_time`).
  - **مستودع المالك والتقارير في PostgreSQL (`crates/cafe-db/src/owner_repo.rs`):**
    - النظرة العامة للشبكة (`get_owner_overview`) ومبيعات آخر 7 أيام مقابل الأسبوع السابق، وأداء الفروع، وأحدث الطلبات.
    - إدارة الفروع (`branches`)، والقائمة المركزية (`product_categories`، `products`، `product_variants`، `category_branches`، `product_branches` وتهيئة مخزون الفروع)، ومستخدمي جميع الفروع (`users`) مع سحب الجلسات عند تغيير كلمة المرور أو الحذف الناعم.
    - محرك التقارير المالية (`get_financial_report`) بصافي المبيعات، التكلفة التقديرية والربح والهامش، توزيع وسائل الدفع، التفصيل اليومي، الأكثر مبيعاً، وأداء الكاشير.
    - الإعدادات العامة (`system_settings`)، العملات (`currencies`)، سجل الرقابة (`activity_log`)، وبناء لقطات النسخ الاحتياطي وسجل `backup_records`.
  - **مسارات API واختبارات التكامل (`crates/cafe-api/src/owner.rs` و`stage6_owner_reports_backups_integration.rs`):**
    - إضافة 29 مساراً تحت `/api/v1/owner/*` محمية بدور `UserRole::Owner` شاملة تصدير `CSV` (بترميز `UTF-8 BOM`) وإنشاء وفحص وتنزيل وحذف النسخ المشفرة `.injzbk`.
  - **واجهة Industrial Pro للوحة المالك (`web/src/pages/OwnerWorkspaceView.tsx` و`web/src/styles/owner.css`):**
    - شاشات النظرة العامة (المخطط المزدوج 7 أيام وأشرطة أداء الفروع)، الفروع، القائمة المركزية، التقارير، المستخدمين، والإعدادات/العملات/خزنة النسخ المشفر وسجل النشاط.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `47180556334`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`20` اختبار وحدة وتكامل `20 passed; 0 failed` بما فيها `stage6_owner_reports_backups_integration` و`cafe-security::backup` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build (Alpha / Beta / Stable)` Run `47181193813` للوسم `v0.1.0-alpha.6`: نجح (`11m39s`) ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.6` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.6_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (تنفيذي سطح المكتب لنظام Windows)
    - `cafe-server.exe` (خادم الشبكة المحلية Rust + PostgreSQL)
- **أين توقفنا:**
  - اكتملت المرحلة 6 واجتازت جميع الاختبارات وفحوصات البناء على GitHub (`20 passed; 0 failed`)، وتمت مزامنة النسخة المحلية والمستودع الخاص على الوسم `v0.1.0-alpha.6`.
- **الخطوة القادمة (`v0.1.0-alpha.7`):**
  - تنفيذ الطباعة الحرارية الأصلية `ESC/POS` لإيصالات الكاشير وتذاكر المطبخ وإعدادات الطابعات وتغليف `Tauri v2` الكامل للانتقال إلى مرحلة `beta`.

### المرحلة 5 (`v0.1.0-alpha.5`) — لوحة مدير الفرع والمخزون والموظفون ✅
- **ما تم تنفيذه:**
  - **مستودع مدير الفرع في PostgreSQL (`crates/cafe-db/src/manager_repo.rs`):**
    - ملخص لوحة الفرع (`get_branch_overview`) بمبيعات اليوم، التذاكر المفتوحة، إشغال الطاولات، تنبيهات نفاد/انخفاض المخزون، الأصناف الموقوفة، وأحدث 8 طلبات.
    - جرد المخزون (`list_branch_inventory`)، سجل الحركات (`list_inventory_history`)، وتعديل الكميات (`adjust_inventory`: إضافة/خصم/ضبط مع قفل الصفوف `FOR UPDATE` والتسجيل التلقائي في `inventory_history`).
    - التحكم في التوفر على مستوى الفرع (`set_category_availability`, `set_product_availability`, `set_variant_availability`) مع التأثير الفوري على كتالوج الكاشير والتحقق من الطلبات.
    - إدارة طاقم الفرع (`list_branch_staff`, `create_branch_staff`, `update_branch_staff`, `reset_branch_staff_password`, `delete_branch_staff`) مع تقييد الأدوار (`cashier`/`waiter`/`employee`) وإنهاء جلسات `user_sessions` فوراً عند تغيير كلمة المرور أو الحذف الناعم.
  - **مسارات API واختبارات التكامل (`crates/cafe-api/src/manager.rs` و`stage5_branch_manager_integration.rs`):**
    - إضافة 13 مساراً تحت `/api/v1/manager/*` محمية بدور `owner | branch_manager` وعزل الفرع مع تسجيل `activity_log` وبث أحداث `inventory_updated` و`availability_updated` و`staff_updated` لحظياً عبر WebSocket.
  - **واجهة Industrial Pro لمدير الفرع (`web/src/pages/BranchManagerView.tsx` و`web/src/styles/manager.css`):**
    - شاشات النظرة العامة، المخزون وسجل الحركات، توفر الفئات والمنتجات والأحجام، وإدارة الموظفين، مع تزامن لحظي عبر `useBranchRealtime` في كل من شاشة المدير والكاشير.
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `46997421340`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`16` اختبار وحدة وتكامل بما فيها `stage5_branch_manager_integration` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build` Run `46997813290` للوسم `v0.1.0-alpha.5`: نجح ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.5` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.5_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (تنفيذي سطح المكتب لنظام Windows)
    - `cafe-server.exe` (خادم الشبكة المحلية Rust + PostgreSQL)
- **أين توقفنا:**
  - اكتملت المرحلة 5 واجتازت جميع الاختبارات وفحوصات البناء على GitHub (`16 passed; 0 failed`)، وتمت مزامنة النسخة المحلية والمستودع الخاص على الوسم `v0.1.0-alpha.5`.
- **الخطوة القادمة (`v0.1.0-alpha.6`):**
  - تنفيذ لوحة المالك الشاملة: إدارة الفروع، القوائم المركزية، التقارير والتحليلات المالية، العملات والضرائب والإعدادات العامة، والنسخ الاحتياطي المشفر والمحمي ببصمة SHA-256.

### المرحلة 4 (`v0.1.0-alpha.4`) — النادل والطاولات والمطبخ اللحظي WebSockets ✅
- **ما تم تنفيذه:**
  - **مستودع العمليات والطاولات والمطبخ (`crates/cafe-db/src/ops_repo.rs`):**
    - بناء استعلام قائمة المطبخ `list_kds_queue` المرتبة بالأقدم أولاً والمجمعة حسب الفئة، وتنفيذ انتقالات حالات الطلب `transition_order_status` عبر آلة الحالات المعتمدة `OrderStatus::can_transition_to`.
    - إدارة صالة الطاولات (`list_floor_tables`, `update_table_status` مع منع تحرير طاولة عليها طلب مفتوح)، وإدارة الحجوزات (`list_reservations`, `create_reservation`, `update_reservation_status`)، وإدارة طلبات إضافة الطاولات وموافقة/رفض المدير مع إنشاء الطاولة ذرياً (`respond_table_request`).
  - **مركز البث اللحظي ومسارات API (`crates/cafe-api/src/realtime.rs` و`crates/cafe-api/src/ops.rs`):**
    - قناة بث لحظية معزولة لكل فرع (`RealtimeHub`) ومسار `GET /ws/branch` المحمي بالجلسة وتفعيل العتاد وعزل الفروع عبر المستخلص `WsBranchAuth` قبل الترقية، مع بث الأحداث التلقائي عند إنشاء/دفع/إلغاء الطلبات وتغيير حالات المطبخ والطاولات والحجوزات.
    - مسارات: `GET /api/v1/kds/queue`، `POST /api/v1/orders/{id}/status`، `GET/POST /api/v1/floor/tables`، `GET/POST /api/v1/floor/reservations`، و`GET/POST /api/v1/floor/table-requests/{id}/respond` مع اختبارات التكامل `stage4_ops_kds_integration.rs`.
  - **شاشات الصالة والمطبخ اللحظية (`web/src/lib/realtime.ts`, `WaiterFloorView.tsx`, `KitchenDisplayView.tsx`):**
    - خطاف `useBranchRealtime` بإعادة اتصال تلقائية (`Exponential Backoff`) وربطه بشاشات الكاشير والنادل والمطبخ.
    - شاشة المطبخ اللحظية `KitchenDisplayView` (مؤقت ثوانٍ متدرج وتنبيه التأخير، تجميع حسب الفئة، وأزرار لمس `52px` للتحضير والجاهزية والتسليم) وشاشة الصالة والحجوزات وطلبات الطاولات `WaiterFloorView` (إنشاء طلب صالة سريع مباشرة للطاولة).
- **نتائج الاختبارات والبناء على GitHub:**
  - `CI` Run `46991725082`: نجحت جميع الوظائف الثلاث (`Frontend (React + TypeScript)`, `Rust Workspace + PostgreSQL Tests` شاملة `clippy` و`15` اختبار وحدة وتكامل بما فيها `stage4_ops_kds_integration` على PostgreSQL 16 و`cargo fmt`, `Tauri v2 Desktop Check (Windows)`).
  - `Release Build` Run `46992212951` للوسم `v0.1.0-alpha.4`: نجح ونُشر كـ Pre-release على الرابط `https://github.com/ABDO-TECK/injezly-cafe-rust/releases/tag/v0.1.0-alpha.4` مع المخرجات التالية:
    - `Injezly.Cafe_0.1.0-alpha.4_x64-setup.exe` (مثبت Windows Tauri v2)
    - `cafe-desktop.exe` (تنفيذي سطح المكتب لنظام Windows)
    - `cafe-server.exe` (خادم الشبكة المحلية Rust + PostgreSQL)
- **أين توقفنا:**
  - اكتملت المرحلة 4 واجتازت جميع الاختبارات وفحوصات البناء على GitHub (`15 passed; 0 failed`)، وتمت مزامنة النسخة المحلية والمستودع الخاص على الوسم `v0.1.0-alpha.4`.
- **الخطوة القادمة (`v0.1.0-alpha.5`):**
  - تنفيذ لوحة مدير الفرع الكاملة: تعديل كميات المخزون وسجل الحركات (`inventory_history`)، تبديل التوفر على مستوى الفرع (الفئات/المنتجات/الأحجام)، وإدارة موظفي الفرع.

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
