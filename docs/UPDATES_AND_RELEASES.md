# دليل نظام التحديثات التفاضلي وتسلسل الإصدارات (`Updater & Release Sequence`)

يشرح هذا الدليل آلية عمل نظام التحديثات الذكي في **Injezly Cafe Rust**، وكيفية تسلسل الإصدارات بين قناتي **`beta`** و**`stable`**، وقائمة الملفات الدقيقة الواجب تحديثها مع كل إصدار.

---

## 1. فلسفة التحديث ذات المستويات الثلاثة (`3-Tier Update Architecture`)

لا يجبر النظام المستخدم على تحميل المُثبّت الكامل (`~47.5 MB`) من أجل إصلاح بسيط أو ميزة جديدة؛ بل يختار تلقائياً أصغر حزمة آمنة ومتاحة وفق التسلسل التالي:

| المستوى | الصيغة / الملف | الحجم النموذجي | متى يُستخدم؟ | ما الذي يُعدَّل على جهاز العميل؟ |
|---|---|---|---|---|
| **1. فرق ثنائي تفاضلي (`Binary Delta`)** | `Injezly-Cafe-delta-<from>-to-<to>.injzpatch` | **~0.5 – 2 MB** *(مثال فعلي: `1.08 MB` في `beta.5 → beta.6`)* | عند الترقية من الإصدار السابق مباشرة (أو من آخر `stable` سابق) عبر خوارزمية `qbsdiff` داخل صيغة `INJZPATCH1`. | البايتات المعدلة فقط في الملفات التنفيذية المتغيرة (`0` بايت للملفات غير المتغيرة). |
| **2. فرق ملفات التطبيق (`AppFileDiff`)** | `Injezly-Cafe-<ver>-app-files.zip` | **~12.5 MB** | آلية احتياطية ذكية عندما يقفز العميل عبر عدة إصدارات دون ملف `.injzpatch` مباشر أو عند الترقية بين `beta` و`stable`. | يتحقق المحدّث من بصمة `SHA-256` في `update-manifest.json` ويستخرج **الملفات المختلفة فقط** (لا يحتوي على PostgreSQL أو `vc_redist`). |
| **3. المُثبّت الكامل (`Full Setup`)** | `Injezly-Cafe-<ver>-Windows-x64-Setup.exe` | **~47.5 MB** | للأجهزة الجديدة التي لا تملك النظام أصلاً، **ويُبنى ويُرفع مع كل إصدار (Beta وStable)** دون استثناء. | تثبيت كامل شامل التطبيق + الخادم + PostgreSQL 16 + `vc_redist.x64` + `WebView2` + إعدادات الجدار الناري. |

### حماية بيانات العميل والتراجع الآمن (`Rollback & Protected Paths`)
- تمنع مكتبة [`crates/cafe-updater`](../crates/cafe-updater/src/patch.rs) وسكربت التطبيق [`installer/scripts/apply-update.ps1`](../installer/scripts/apply-update.ps1) المساس نهائياً بمسارات العميل الحساسة:
  - `pgsql/` (ثنائيات قاعدة البيانات)
  - `pgdata/` أو `C:\ProgramData\InjezlyCafe\` (بيانات المبيعات والفروع والمستخدمين)
  - `backups/` و`updates/`
  - `.env` و`unins000.exe` و`unins000.dat`
- قبل استبدال أي ملف تنفيذي أثناء التطبيق، يقوم التطبيق بإغلاق خادم Axum وPostgreSQL بنظافة، وينسخ `apply-update.ps1` الملفات القديمة إلى مجلد `updates/rollback/<from_version>/`، وإذا فشل استبدال أي ملف يقوم بالتراجع التلقائي فوراً ثم يعيد تشغيل `InjezlyCafe.exe`.

---

## 2. قاعدة التسلسل الإلزامي بين `Beta` و`Stable` (Release Lifecycle)

> **القاعدة الذهبية:** أي تعديل جديد — سواء إصلاح عطل (`bugfix`) أو ميزة (`feature`) — **يبدأ دائماً بإصدار `Beta` ويُرفع معه `Setup.exe` كامل أيضاً، حتى لو كان في السوق نسخة `Stable` منشورة بالفعل**.

```text
  [v0.2.0-beta.5] ──(delta 1.08 MB)──▶ [v0.2.0-beta.6] ──▶ ... ──▶ [v1.0.0 (STABLE)]
                                                                          │
                     ┌────────────── أي إصلاح أو ميزة جديدة بعد الاستقرار ──┘
                     ▼
             [v1.0.1-beta.1]  (أو v1.1.0-beta.1 للميزات الأكبر — ينشر مع delta + app-files + Setup.exe)
                     │
             (تحقق واختبار فعلي على قناة Beta)
                     │
                     ▼
             [v1.0.1 (STABLE)] (ينشر مع delta من v1.0.0 ومن v1.0.1-beta.1 + Setup.exe كامل)
```

### لماذا هذا التسلسل مهم عملياً؟
1. **حماية العملاء على قناة `Stable`:** العملاء المضبوطون على قناة `stable` لن يستقبلوا أي إصدار تجريبي `vX.Y.Z-beta.N` حتى يجتاز الاختبار الحقيقي.
2. **سلوك التحويل بين القنوات وقاعدة الترقيم بعد `v1.0.0`:**
   - يطبق [`crates/cafe-updater/src/client.rs`](../crates/cafe-updater/src/client.rs) (`resolve_channel_manifests`) قاعدة المقارنة الصارمة **`candidate > current`** في كلتا القناتين (`beta` و`stable`)، ولا يقوم بأي **رجوع عكسي تلقائي (`No Automatic Downgrade`)** لحماية ترحيلات قاعدة البيانات (`PostgreSQL migrations`) وبيانات العميل.
   - لذلك، إذا قام جهاز يعمل على `v1.0.0` بالتحويل إلى قناة **`beta`** فلن يرجع إلى `v0.2.0-beta.40` الأقدم، بل سيبقى محدثاً حتى يصدر إصدار اختباري جديد أعلى من `v1.0.0`.
   - **إلزامي بعد `v1.0.0`:** كل إصدار اختباري جديد يُرقَّم أعلى من النسخة المستقرة — **`v1.0.1-beta.1`** لإصلاحات الأخطاء أو **`v1.1.0-beta.1`** للميزات الجديدة — فيستلمه جهاز الاختبار على قناة `beta` فوراً بينما تظل أجهزة العملاء على `stable` محمية حتى يُنشر الإصدار المستقر المطابق.
3. **سهولة التحول بين القنوات:**
   - المطورون ومواقع الاختبار يعملون على قناة `beta` فيستلمون التحديثات التفاضلية أولاً بأول.
   - بمجرد نشر النسخة المستقرة `v1.0.0` (أو `v1.0.1`)، يكتشف التطبيق لدى مستخدمي `beta` توفر ترقية مستقرة ويُظهر زر **"الترقية للنسخة المستقرة (Stable)"** بضغطة واحدة عبر حقل `stable_migration_available`.
4. **جسر التحديث التفاضلي المزدوج في `release.yml`:**
   - في كل تشغيل لـ [`.github/workflows/release.yml`](../.github/workflows/release.yml):
     - أي وسم يحتوي على شرطة `-` (مثل `v0.2.0-beta.6` أو `v1.0.1-beta.1`) يُصنَّف تلقائياً كـ `channel = "beta"` و`prerelease = true`.
     - أي وسم بدون شرطة (مثل `v1.0.0` أو `v1.0.1`) يُصنَّف تلقائياً كـ `channel = "stable"` و`prerelease = false`.
     - يقوم السكربت تلقائياً بتحميل `*-app-files.zip` من **آخر إصدار سابق** ومن **آخر إصدار Stable سابق** (إن وُجد واختَلف عنه)، ويولّد ملف `.injzpatch` لكل منهما، ويفحص تطابقه بايت ببايت عبر `cafe-patchgen verify` قبل نشر الإصدار!
     - بذلك يضمن كل من عميل `Stable` القديم ومُختبِر `Beta` الحديث الحصول على تحديث `.injzpatch` صغير عند انتقاله للإصدار المستقر الجديد.

---

## 3. قائمة الـ 18 ملفاً لتحديث رقم الإصدار (`Version Bump Checklist`)

عند تجهيز أي إصدار جديد (مثلاً من `0.2.0-beta.6` إلى `0.2.0-beta.7` أو `1.0.0`)، يجب تحديث رقم الإصدار في **جميع** هذه الملفات فقط:

1. `Cargo.toml` (`[workspace.package] version`)
2. `crates/cafe-desktop/tauri.conf.json` (`"version"`)
3. `web/package.json` (`"version"`)
4. `installer/injezly-cafe.iss` (`#define AppVersion`)
5. `installer/prepare-bundle.ps1` (`[string]$Version = "..."`)
6. `crates/cafe-api/src/lib.rs` (نسخة التطبيق الممررة إلى `AppState::new` في الاختبارات الداخلية)
7. `crates/cafe-api/tests/stage1_integration.rs`
8. `crates/cafe-api/tests/stage3_pos_integration.rs`
9. `crates/cafe-api/tests/stage4_ops_kds_integration.rs`
10. `crates/cafe-api/tests/stage5_branch_manager_integration.rs`
11. `crates/cafe-api/tests/stage6_owner_reports_backups_integration.rs`
12. `crates/cafe-api/tests/stage7_printer_escpos_integration.rs` (موضعان: `AppState::new` وتأكيد JSON للنسخة)
13. `crates/cafe-api/tests/stage8_beta_hardening_integration.rs`
14. `web/src/pages/ActivationPage.tsx`
15. `web/src/pages/ClockTamperedPage.tsx`
16. `web/src/pages/ConnectionStatusPage.tsx`
17. `web/src/pages/LoginPage.tsx`
18. `web/src/pages/RoleWorkspacePage.tsx` (النسخة الافتراضية الاحتياطية `health?.version ?? 'v...'` وإدخال المرحلة الحالية في جدول السجل)

> ⚠️ **تنبيه مهم (لا تعدّل هذه القيم الوهمية بالخطأ):**
> الملفات [`crates/cafe-updater/src/lib.rs`](../crates/cafe-updater/src/lib.rs) و[`crates/cafe-api/tests/stage9_updater_integration.rs`](../crates/cafe-api/tests/stage9_updater_integration.rs) تحتوي على سلاسل إصدارات ثابتة (`0.2.0-beta.5` → `0.2.0-beta.6` / `0.2.0`) كبيانات اختبار وحدات وتكامل لمحاكاة الترقية من إصدار قديم إلى أحدث؛ **اتركها كما هي** إلا عند تغيير منطق الاختبار نفسه.

قبل عمل Commit، تحقّق عبر:
```powershell
git grep -n "<OLD_VERSION>"
```
للتأكد من عدم نسيان أي ملف من الـ 18.

---

## 4. التحقق بعد النشر (`Post-Release Verification`)

بعد انتهاء `Release Build` بنجاح، شغّل:
```powershell
gh release view vX.Y.Z-beta.N --json tagName,isPrerelease,url,assets
```
وتأكد من تحقق النقاط التالية:
1. وجود `Injezly-Cafe-delta-<prev>-to-<ver>.injzpatch` (والتحقق من حجمه الصغير).
2. وجود `Injezly-Cafe-<ver>-app-files.zip`.
3. وجود `Injezly-Cafe-<ver>-Windows-x64-Setup.exe`.
4. وجود `update-manifest.json` محتوياً مصفوفة `deltas` غير فارغة + `app_bundle` + `full_setup`.
5. وجود `SHA256SUMS.txt`.

---

## 5. توزيع التحديثات: المستودع الخاص مقابل توزيع العملاء

- **أثناء التطوير الداخلي على المستودع الخاص (`ABDO-TECK/injezly-cafe-rust`):**
  - أضف في صفحة **المالك → التحديثات** رمز GitHub Fine-Grained PAT بصلاحية `Contents: Read-only` لهذا المستودع فقط.
  - يظل هذا الرمز محفوظاً على جهاز الاختبار داخل جدول إعدادات النظام في PostgreSQL ولا يدخل Git أبداً.
- **عند التوزيع التجاري للعملاء لاحقاً:**
  - **الخيار الموصى به:** إنشاء مستودع عام مخصص **للإصدارات والملفات التنفيذية فقط** (دون رفع الكود المصدري فيه)، وضبطه في إعدادات المحدّث كـ `GitHub Releases` بدون أي PAT لدى العميل.
  - **أو بديل مخصص:** استضافة ملف `update-manifest.json` وملفات `.injzpatch` / `.zip` / `.exe` خلف خادم `HTTPS` خاص بمفتاح/تحقق ترخيص.
