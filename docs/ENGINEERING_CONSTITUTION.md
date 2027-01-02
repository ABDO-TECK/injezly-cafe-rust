# الدستور الهندسي ودليل العمل — Injezly Cafe Rust (`Engineering Constitution`)

> هذا المستند هو **المرجع الدائم والملزم** لأي مطوّر بشري أو نموذج ذكاء اصطناعي (`AI Agent`) يعمل على مشروع **Injezly Cafe Rust** (`c:\xampp\htdocs\injezly_cafe_rust` ↔ `ABDO-TECK/injezly-cafe-rust`).
> للملخص التنفيذي السريع للمساعدات الذكية راجع [`AGENTS.md`](../AGENTS.md)، ولشرح التحديثات التفاضلية وقنوات الإطلاق راجع [`UPDATES_AND_RELEASES.md`](UPDATES_AND_RELEASES.md).

---

## 1. المبادئ والخطوط الحمراء (Non-Negotiable Rules)

1. **نطاق العمل الحصري:** جميع التعديلات تتم داخل `injezly_cafe_rust` فقط.
   - **يُمنع تماماً** تعديل مجلد Laravel المرجعي (`c:\xampp\htdocs\injezly_cafe_laravel`) أو مجلد المرجع التصميمي (`design-reference/Injezly-Industrial-Pro/`).
2. **استعلامات SQLx في وقت التشغيل فقط (Runtime SQLx Only):**
   - يُلزم استخدام `sqlx::query` و`sqlx::query_as` و`sqlx::query_scalar`.
   - **يُمنع** استخدام ماكرو `sqlx::query!` أو `sqlx::query_as!` حتى يبقى البناء والاختبار قابلين للعمل دون قاعدة بيانات وقت الترجمة.
3. **لا وسم ولا إصدار قبل نجاح `CI` بنسبة 100%:**
   - لأن بيئة التطوير على Windows قد لا تحتوي على `rustc`/`cargo` محلياً، يُعد GitHub Actions [`CI`](../.github/workflows/ci.yml) هو بوابة التحقق الحتمية للكود المكتوب بلغة Rust.
   - لا يُنشأ أي Tag إلا بعد دفع التعديلات على `main` والتحقق من نجاح الوظائف الأربع (`Frontend`, `Tauri v2 Desktop Check`, `Rust Workspace + PostgreSQL Tests`, `Security & Dependency Audit`).
4. **قاعدة Beta أولاً دائماً والتحويل بين القنوات (`Beta-First Always & Post-Stable Channel Rule`):**
   - كل إصلاح عطل أو إضافة ميزة جديدة **يجب** أن يصدر أولاً على قناة **`beta`** (`vX.Y.Z-beta.N`) — **حتى بعد إطلاق النسخة المستقرة (`v1.0.0+`) وتشغيلها لدى العملاء**.
   - كل إصدار (`beta` أو `stable`) يجب أن يتضمن مخرجات التحديث التفاضلي **إضافةً إلى مُثبّت `Windows-x64-Setup.exe` الكامل** لمن لا يملك نسخة مثبّتة مسبقاً.
   - **آلية التحويل بين القنوات ومنع الرجوع العكسي (`crates/cafe-updater/src/client.rs::resolve_channel_manifests` و`UpdatesWorkspaceView.tsx`):**
     - التحويل إلى قناة **`beta`** يعرض أحدث إصدار `beta` (أو `stable` أحدث) بشرط أن يكون رقم `SemVer` **أعلى صراحةً** من المثبّت حالياً (`candidate > current`).
     - التحويل إلى قناة **`stable`** يعرض أحدث إصدار `stable` أعلى من المثبّت حالياً (`candidate > current`)؛ وعند صدور نسخة `stable` مطابقة/أحدث لمستخدمي `beta` يظهر شريط الترقية بضغطة واحدة عبر `stable_migration_available`.
     - **منع الرجوع العكسي التلقائي (No Automatic Downgrade):** لا يقوم المحدّث أبداً بالرجوع تلقائياً لإصدار أقدم (`candidate <= current`) لحماية ترحيلات قاعدة البيانات (`PostgreSQL migrations`) وبيانات العميل — لذلك إذا حوّل جهاز يعمل على `v1.0.0` إلى قناة `beta` فلن يرجع إلى `v0.2.0-beta.40` القديمة بل سيبقى محدثاً حتى يصدر `beta` أعلى من `v1.0.0`.
   - **قاعدة الترقيم الإلزامية بعد الاستقرار (`v1.0.0+`):** كل إصدار اختباري جديد بعد `v1.0.0` يجب أن يحمل رقماً أعلى منها:
     - **`v1.0.1-beta.1`** لإصلاحات الأخطاء والتحسينات الصغيرة.
     - **`v1.1.0-beta.1`** للميزات الجديدة.
     بذلك يستقبل جهاز الاختبار على قناة `beta` الإصدار الجديد فوراً بينما تظل أجهزة العملاء على قناة `stable` محمية على `v1.0.0` حتى يُعتمد ويُنشر `v1.0.1` أو `v1.1.0` المستقر.
   - تفاصيل التسلسل الكاملة موثقة في [`UPDATES_AND_RELEASES.md`](UPDATES_AND_RELEASES.md).
5. **أمان الأسرار وبيانات العملاء:**
   - **يُمنع** رفع ملف `.env` أو أي مفاتيح أو GitHub PATs إلى Git.
   - **يُمنع** المساس بملفات العميل الحساسة أثناء التحديث: `pgsql/` و`pgdata/` و`backups/` و`updates/` و`.env` و`unins000.exe` و`unins000.dat`.
6. **الصدق الهندسي والتوثيق الحي:**
   - لا تدّعِ نجاح أي اختبار أو بناء ما لم ترَ نتيجته المباشرة بعد آخر تعديل.
   - حدّث [`PROGRESS.md`](PROGRESS.md) وحافظ على تطابق `main` المحلي مع `origin/main` دائماً قبل إنهاء المهمة.
7. **ضمان عدم الكسر (`Zero-Regression Guarantee`):**
   - **يُمنع** أن يؤدي أي إصلاح عطل أو إضافة ميزة جديدة إلى كسر أي ميزة أو سلوك عامل حالياً في النظام (واجهات API، رموز حالة HTTP مثل `422` مقابل `403`، ترحيلات قاعدة البيانات والقوالب المحفوظة، صلاحيات الأدوار الخمسة، `RTL`/`LTR`، وضعي `Dark`/`Light`، الطباعة، أو بدء/إغلاق سطح المكتب والمحدّث).
   - يجب تنفيذ فحص نطاق التأثير (`Blast-Radius Check`) قبل التعديل ومصفوفة عدم الكسر بعد التعديل وفق مهارة [`non-regression-verification`](../.agents/skills/non-regression-verification/SKILL.md).
8. **بوابة الاختبارات الدائمة: القوة والأداء والضغط والحماية والتحصين الإلزامي (`Permanent Load, Resilience & Security Gate`):**
   - كل إصلاح عطل أو إضافة ميزة جديدة **يجب** أن يضيف **اختبارات دائمة غير مؤقتة** (`Permanent Tests Only`) تُشغَّل تلقائياً في كل `CI` قادم وتشمل الطبقات الثلاث:
     1. **اختبارات وظيفية وحدود وصلابة الكود (`stageN` + `resilience-and-property-testing`):** ثوابت مالية دقيقة بـ `rust_decimal`، حالات شاذة ومدخلات تالفة، انتقالات آلة الحالات غير القانونية، ومقاومة التكرار والأعطال دون كسر أي ميزة قائمة.
     2. **اختبارات الأداء والضغط والتوازي الدائمة (`stress-and-concurrency-testing`):** اختبارات توازي `tokio::task::JoinSet` داخل `crates/cafe-api/tests/` (`stage30`/`stage34`/`stage36`+) وتحديث/تشغيل سيناريو `k6` الحي (`tests/load/pos_stress.js` و`.github/workflows/load-test.yml`) لضمان عمل كل ميزة أو إصلاح بكامل القوة والصلابة دون `deadlocks` أو `panics` أو تدهور زمن الاستجابة `p(95)`.
     3. **اختبارات الحماية واكتشاف الثغرات الدائمة والتحصين الإلزامي (`security-audit` + `adversarial-security-testing` + `npm audit` + `cargo audit`):** فحص هجومي (`STRIDE` + اختبارات سلبية) لكشف ثغرات `RBAC`/IDOR، حقن SQL و`CSV`، `XSS`/SVG في الطباعة، `SSRF`، `Zip-Slip`/`Zip-Bomb`، التلاعب بالترخيص (`Ed25519`) أو الساعة، وتسريب الأسرار/السجلات — **مع إلزامية إصلاح وتحصين أي ثغرة أو نقطة ضعف أمنية تُكتشف بأفضل حل هندسي جذري** وإضافة اختبار سلبي دائم يثبت انسدادها قبل أي إطلاق.
9. **مواكبة أحدث تغييرات التقنيات (`Tech Currency`):**
   - قبل استخدام API جديد أو معالجة سلوك مرتبط بإصدار مكتبة أو ترقية اعتمادية، تحقق من أحدث توثيق رسمي متوافق مع الإصدارات المثبّتة في `Cargo.toml` و`web/package.json` عبر **Context7** وفق مهارة [`tech-currency-and-docs`](../.agents/skills/tech-currency-and-docs/SKILL.md).

---

## 2. دليل المهارات الهندسية المدمجة (`.agents/skills/`)

يحتوي المستودع على **10 مهارات متخصصة (`SKILL.md`)** محلية ومراجَعة أمنياً (دون أي سكربتات تثبيت خارجية غير موثوقة) يكتشفها Antigravity تلقائياً بنظام التحميل التدريجي (`Progressive Disclosure`) وتُعد ملزمة أثناء التنفيذ:

| المهارة | المسار | المصدر المرجعي | متى تُفعَّل في دورة العمل |
|---|---|---|---|
| `security-audit` | [`.agents/skills/security-audit/SKILL.md`](../.agents/skills/security-audit/SKILL.md) | `trailofbits/skills` + `semgrep/skills` + `affaan-m/ECC` | الخطوات 1، 2، 4، 5 — تدقيق `RBAC`/IDOR/SQL/XSS/`CSV`/`raw_device`/الأسرار/الاعتماديات والتحصين الإلزامي |
| `adversarial-security-testing` | [`.agents/skills/adversarial-security-testing/SKILL.md`](../.agents/skills/adversarial-security-testing/SKILL.md) | `cloudflare/security-audit-skill` + `trailofbits/skills` | الخطوات 2، 4، 5 — نمذجة التهديدات `STRIDE` وصيد الثغرات هجومياً واختبارات الاستغلال السلبية الدائمة |
| `stress-and-concurrency-testing` | [`.agents/skills/stress-and-concurrency-testing/SKILL.md`](../.agents/skills/stress-and-concurrency-testing/SKILL.md) | `sickn33/agentic-awesome-skills` (`k6-load-testing`) + `trailofbits/skills` | الخطوتان 4 و5 — اختبارات `tokio::JoinSet` (`stage30`/`34`/`36`) و`k6` (`pos_stress.js` + `load-test.yml`) |
| `resilience-and-property-testing` | [`.agents/skills/resilience-and-property-testing/SKILL.md`](../.agents/skills/resilience-and-property-testing/SKILL.md) | `trailofbits/skills` + `testing-best-practices` + `qaskills.sh` | الخطوتان 4 و5 — ثوابت المال (`Decimal`)، الحدود والشواذ، آلة الحالات، مقاومة التكرار والأعطال، واختبارات `E2E` |
| `non-regression-verification` | [`.agents/skills/non-regression-verification/SKILL.md`](../.agents/skills/non-regression-verification/SKILL.md) | `obra/superpowers` + `trailofbits/skills` + `garrytan/gstack` | الخطوات 2، 4، 5، 8 — منع الكسر وإثبات التحقق بالأدلة قبل الإغلاق |
| `rust-axum-sqlx-stack` | [`.agents/skills/rust-axum-sqlx-stack/SKILL.md`](../.agents/skills/rust-axum-sqlx-stack/SKILL.md) | `leonardomso/rust-skills` (مكيّف مع Runtime SQLx) | الخطوة 4 — أي تعديل على `.rs` أو `Cargo.toml` أو Axum/SQLx |
| `postgres-performance` | [`.agents/skills/postgres-performance/SKILL.md`](../.agents/skills/postgres-performance/SKILL.md) | `supabase/agent-skills` | الخطوتان 2 و4 — الترحيلات الآمنة، الفهارس، الأقفال، وأداء PostgreSQL 16 |
| `tauri-react-ui-quality` | [`.agents/skills/tauri-react-ui-quality/SKILL.md`](../.agents/skills/tauri-react-ui-quality/SKILL.md) | `full-stack-skills/tauri-skills` + `vercel-labs/agent-skills` | الخطوة 4 — تعديلات `web/` و`cafe-desktop` (`Tauri v2` و`React 19` و`Dark/Light` و`RTL/LTR`) |
| `frontend-design-system` | [`.agents/skills/frontend-design-system/SKILL.md`](../.agents/skills/frontend-design-system/SKILL.md) | `anthropics/skills` (`frontend-design`) + `vercel-labs/agent-skills` + `podo/design-agent-skills` | الخطوتان 1 و4 — جودة التصميم البصري، `IIDS v1.0`، `WCAG AA`، راحة `POS`، والحالات الأربع (`Loading/Empty/Error/Offline`) |
| `tech-currency-and-docs` | [`.agents/skills/tech-currency-and-docs/SKILL.md`](../.agents/skills/tech-currency-and-docs/SKILL.md) | `upstash/context7` (MCP) | الخطوتان 1 و4 — جلب أحدث توثيق رسمي حسب الإصدار الدقيق ونظافة سلسلة التوريد |

---

## 3. خريطة معمارية المشروع (`Workspace Architecture`)

| المكون / المسار | الدور الهندسي |
|---|---|
| `crates/cafe-domain` | الـ Domain enums الـ 10 الرسمية، آلة حالات الطلبات (Order State Machine)، والحسابات المالية الدقيقة عبر `rust_decimal` (لا floats أبداً في المال). |
| `crates/cafe-db` | مجمع اتصالات PostgreSQL (`SQLx`)، الترحيلات (`migrations`)، فحوصات الصحة، والمستودعات المعزولة حسب `branch_id`. |
| `crates/cafe-api` | خادم Axum (REST + WebSockets)، ترويسات الأمان، المصادقة وRBAC، مضيف ملفات SPA، ومسارات المالك والتقارير والطابعات والتحديثات (`/api/v1/owner/updates/*`). |
| `crates/cafe-updater` | محرك التحديثات التفاضلي الثنائي (`qbsdiff` بصيغة `INJZPATCH1` / `.injzpatch`)، مقارنة الملفات (`AppFileDiff`)، قارئ `SemVer` المزدوج للقنوات، عميل GitHub/HTTPS، وأداة `cafe-patchgen`. |
| `crates/cafe-server` | ملف الخادم المستقل (`cafe-server.exe`) للعمل على الشبكة المحلية `0.0.0.0:8080` مع تشغيل `PostgreSQL 16` المدمج (`embedded_pg.rs`). |
| `crates/cafe-desktop` | تطبيق سطح المكتب `Tauri v2` (`InjezlyCafe.exe`) كـ Master Node يدمج الواجهة والخادم وPostgreSQL 16 ويضمن الإغلاق الآمن والنظيف عند الضغط على `X`. |
| `web/` | واجهة `React 19 + TypeScript + Vite` الموحدة وفق نظام التصميم `IIDS v1.0` (`#101113` / `#181A1E` / `#FF783E`) باللغتين العربية (`RTL`) والإنجليزية (`LTR`). |
| `installer/` | ملفات `Inno Setup 6` (`injezly-cafe.iss`)، سكربت التحضير واختبار الدخان (`prepare-bundle.ps1`)، وسكربتات التهيئة والتحديث والتراجع (`scripts/init-db.ps1`, `scripts/apply-update.ps1`). |

---

## 4. دورة التطوير الإلزامية من 8 خطوات (Mandatory 8-Step Workflow)

سواء كنت تعالج خطأً ظاهراً لدى المستخدم أو تضيف ميزة جديدة من خارطة الطريق، اتبع هذا التسلسل بالترتيب:

### الخطوة 1 — الفحص الأولي وإعادة الإنتاج (`Analyze & Reproduce`)
- اقرأ السجلات (`C:\ProgramData\InjezlyCafe\boot.log`, `updates\update.log`, أو سجلات المتصفح/الكونسول) ولقطات الشاشة بدقة.
- افحص الكود المرتبط بالمشكلة بطريقة القراءة فقط قبل كتابة أي تعديل:
  - الواجهة: `web/src/pages/*`, `web/src/components/iids/*`, `web/src/styles/base.css`.
  - الخادم: `crates/cafe-api/src/*`, `crates/cafe-db/src/*`, `crates/cafe-server/src/*`.
  - المثبّت أو المحدّث: `installer/*`, `crates/cafe-updater/src/*`.

### الخطوة 2 — تحديد السبب الجذري ونطاق التأثير (`Verify Root Cause & Scope`)
- لا تكتفِ بتغطية الأعراض؛ حدد السبب الجذري بدقة (مثال: `display: inline-block` على عنصر `<td>`، أو تعارض منفذ مع Hyper-V `49152–65535`).
- تحقق من تأثير الحل على جميع الأدوار (`owner`, `branch_manager`, `cashier`, `waiter`, `kitchen`) وعلى الاتجاهين `RTL` (العربية) و`LTR` (الإنجليزية).

### الخطوة 3 — فتح GitHub Issue مفصّلة بجميع الخطوات (`Record on GitHub`)
- **إلزامي قبل كتابة أي كود** لكل إصلاح أو ميزة جديدة: افتح Issue على المستودع `ABDO-TECK/injezly-cafe-rust` باستخدام قوالب `.github/ISSUE_TEMPLATE/` وتضمّن فيها **كافة التفاصيل**:
  - وصف المشكلة أو الهدف من الميزة ونطاق التأثير.
  - السبب الجذري أو التصميم الهندسي المعتمد.
  - **خطة التنفيذ خطوة بخطوة** (الملفات المتأثرة، الترحيلات، واجهات API/UI).
  - معايير القبول (**Acceptance Criteria**).
  - **خطة الاختبارات الدائمة**: الوظيفية/الحدود، اختبارات الأداء والضغط والتوازي (`JoinSet` / `k6`)، واختبارات الحماية وكشف الثغرات (`STRIDE` / السلبية).
  - الإصدار الـ `beta` المستهدف (بعد `v1.0.0`: `v1.0.1-beta.N` للإصلاحات أو `v1.1.0-beta.N` للميزات).
  ```powershell
  # مثال لإبلاغ عطل:
  gh issue create --title "[Bug]: وصف مختصر للمشكلة" --label "bug" --body "الأعراض، السبب الجذري، خطة التنفيذ خطوة بخطوة، معايير القبول، خطة اختبارات الضغط والأمان الدائمة، والإصدار المستهدف v1.0.1-beta.N"

  # مثال لميزة جديدة:
  gh issue create --title "[Feature]: اسم الميزة الجديدة" --label "enhancement" --body "الهدف، التصميم، خطة التنفيذ خطوة بخطوة، معايير القبول، خطة اختبارات الضغط والأمان الدائمة، والإصدار المستهدف v1.1.0-beta.N"
  ```
- اربط رقم الـ Issue في رسالة الـ Commit مثل `fix(ui): ... (#15)` أو `feat(pos): ... (#16)`.

### الخطوة 4 — التنفيذ النظيف وإضافة الاختبارات الدائمة والتحصين الأمني (`Implement, Harden & Add Permanent Tests`)
- **في الخادم (`Rust`):**
  - استعمل `rust_decimal::Decimal` لأي مبالغ أو ضرائب أو خصومات، واستعمل `sqlx::query` / `query_as` / `query_scalar` فقط.
  - تحقّق من أحدث توثيق رسمي متوافق مع الإصدارات المثبّتة عبر [`tech-currency-and-docs`](../.agents/skills/tech-currency-and-docs/SKILL.md) (`Context7`).
  - فعّل قوائم التحقق للمهارات المناسبة (`rust-axum-sqlx-stack`, `postgres-performance`, `security-audit`, `adversarial-security-testing`, `stress-and-concurrency-testing`, `resilience-and-property-testing`).
  - **أضف اختبارات دائمة (لا مؤقتة) في `crates/cafe-api/tests/` تغطي الثلاثي الإلزامي:**
    1. **الصلابة والحدود وعدم الكسر** (`resilience-and-property-testing`: ثوابت `Decimal`، قيم حدية/سالبة/تالفة، انتقالات غير قانونية).
    2. **الأداء والضغط والتوازي** (`stress-and-concurrency-testing`: `tokio::task::JoinSet` وتحديث `tests/load/pos_stress.js` عند المساس بمسار ساخن أو ثقيل).
    3. **الحماية وكشف الثغرات والتحصين الإلزامي** (`security-audit` + `adversarial-security-testing`: اختبارات سلبية ضد `RBAC`/IDOR/SQLi/XSS/CSV/SSRF/Zip-Slip/Tamper — **وأي ثغرة تُكتشف تُصلَح وتُحصَّن فوراً بأفضل حل هندسي جذري**).
- **في الواجهة (`React + CSS`):**
  - التزم بمكونات `web/src/components/iids/` وأنماط `base.css` ومهارتي `tauri-react-ui-quality` و`frontend-design-system` (`IIDS v1.0`, `WCAG AA`, الحالات الأربع `Loading/Empty/Error/Offline`).
  - **ممنوع** وضع `.ids-num` أو `display: inline-block` على `<td>` أو `<th>` مباشرة (يجب إبقاء `display: table-cell` وتغليف الرقم داخلياً بـ `<span className="ids-num">`).
  - ادعم العربية (`RTL`) والإنجليزية (`LTR`) لكل نص جديد عبر `t(ar, en)` وكذلك وضعي `Dark` و`Light`.
- **في السكربتات والمثبّت (`PowerShell` / `Inno Setup`):**
  - على PowerShell 5.1 استعمل `;` وفحص `$LASTEXITCODE` (تجنب `&&` و`||`).
  - تجنب تمرير أنابيب إخراج مفتوحة لعمليات خلفية طويلة مثل `postgres.exe`.

### الخطوة 5 — التحقق المحلي ونجاح `CI` الكامل (`Local Build + Green CI`)
1. اختبر الواجهة وأمان اعتمادياتها محلياً داخل `web/`:
   ```powershell
   Set-Location c:\xampp\htdocs\injezly_cafe_rust\web
   npm run typecheck; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
   npm run build; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
   npm audit --omit=dev --audit-level=high; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
   ```
2. راجع مصفوفة عدم الكسر (`non-regression-verification`) وملخص الأمان (`security-audit` + `adversarial-security-testing`). وعند المساس بمسار ثقيل أو عالي الضغط، شغّل `k6 run tests/load/pos_stress.js` محلياً أو فعّل سير العمل الحي `.github/workflows/load-test.yml` (`gh workflow run load-test.yml`).
3. ارفع رقم الإصدار إلى النسخة الـ `beta` التالية (`vX.Y.Z-beta.N` — بعد `v1.0.0`: `v1.0.1-beta.1` أو `v1.1.0-beta.1`) في جميع ملفات الإصدار المحددة في [`UPDATES_AND_RELEASES.md`](UPDATES_AND_RELEASES.md) (للتغييرات البرمجية التي تشحن إصداراً جديداً للعملاء).
4. التزم بالتعديل وادفعه إلى `main`:
   ```powershell
   Set-Location c:\xampp\htdocs\injezly_cafe_rust
   git add -A
   git commit -m "fix(scope): concise description (#issue)"
   git push origin main
   ```
5. راقب خط `CI` وتأكد من نجاح الوظائف الأربع بنسبة 100% (`exit code 0`):
   ```powershell
   $run = (gh run list --workflow=ci.yml --limit 1 --json databaseId | ConvertFrom-Json)[0].databaseId
   gh run watch $run --exit-status
   ```
   - يتحقق `CI` تلقائياً من: `npm run typecheck`, `npm run build`, `cargo check -p cafe-desktop`, `cargo clippy --workspace --exclude cafe-desktop --all-targets -- -D warnings`, `cargo test --workspace --exclude cafe-desktop` (شاملة `stage1`–`stage36`+), `cargo fmt --all -- --check`, و`Security & Dependency Audit` (`npm audit --omit=dev --audit-level=high` + `cargo audit`).

### الخطوة 6 — إصدار نسخة `Beta` التحققية أولاً (`Publish Beta Release Always`)
- بعد خضار `CI` فقط، أنشئ وادفع الوسم (Tag):
  ```powershell
  git tag -a vX.Y.Z-beta.N -m "Release vX.Y.Z-beta.N: summary"
  git push origin vX.Y.Z-beta.N
  ```
- راقب [`Release Build`](../.github/workflows/release.yml) حتى يكتمل:
  ```powershell
  $relRun = (gh run list --workflow=release.yml --limit 1 --json databaseId | ConvertFrom-Json)[0].databaseId
  gh run watch $relRun --exit-status
  ```
- تحقق من وجود كافة المخرجات الخمسة عبر `gh release view vX.Y.Z-beta.N`:
  1. `Injezly-Cafe-delta-<prev>-to-<ver>.injzpatch` (مُتحقق منه ذاتياً بـ `cafe-patchgen verify`)
  2. `Injezly-Cafe-<ver>-app-files.zip`
  3. `Injezly-Cafe-<ver>-Windows-x64-Setup.exe`
  4. `update-manifest.json`
  5. `SHA256SUMS.txt`

### الخطوة 7 — التجربة الميدانية والترقية إلى `Stable` (`Verify Beta -> Promote Stable`)
- يتم اختبار تحديث الـ `beta` فعلياً على جهاز الاختبار من داخل التطبيق (**المالك → التحديثات → فحص التحديثات الآن**) أو عبر `Setup.exe` إذا شمل التغيير المثبّت أو PostgreSQL.
- **عند استقرار النسخة واعتمادها للإنتاج فقط:** يتم إطلاق الوسم المستقر `vX.Y.Z` (دون `-beta.N`) وفق التسلسل المشروح في [`UPDATES_AND_RELEASES.md`](UPDATES_AND_RELEASES.md).
- أي تعديل جديد بعد `vX.Y.Z` المستقرة يعود فوراً إلى دورة `beta` جديدة (`vX.Y.(Z+1)-beta.1` أو `vX.(Y+1).0-beta.1`) — **ولا يقفز مباشرة إلى `stable` أبداً**.

### الخطوة 8 — التحديث التوثيقي وإغلاق التذكرة والمزامنة (`Document, Close & Sync`)
- سجّل تفاصيل الإصدار في [`PROGRESS.md`](PROGRESS.md) (أرقام تشغيل `CI` و`Release`، الأحجام الفعلية للـ `.injzpatch` و`app-files.zip` و`Setup.exe`، وما تم إصلاحه/إضافته).
- أغلق الـ GitHub Issue بتعليق يوثق رابط الإصدار:
  ```powershell
  gh issue close <issue-number> --comment "Fixed and shipped in vX.Y.Z-beta.N (Verified CI & Release assets)."
  ```
- ادفع تحديث `docs/PROGRESS.md` إلى `origin/main` وتأكد أن `git status` نظيف و`HEAD == origin/main`.

---

## 5. دروس وعقبات تاريخية يجب عدم تكرارها (`Lessons Learned`)

1. **تشغيل PostgreSQL 16 على Windows (`embedded_pg.rs`):**
   - تشغيل `postgres.exe` مباشرة تحت حساب مدير (`Administrator`) يفشل؛ استعمل `pg_ctl.exe -w -t 25 start` دائماً (ينشئ Restricted Token تلقائياً).
   - نطاق المنافذ `49152–65535` قد يكون محجوزاً لـ Hyper-V/WinNAT؛ افحص المنافذ الآمنة بدايةً من `15432` عبر `TcpListener::bind`.
   - مسار البيانات يجب أن يكون ASCII خالصاً (`C:\ProgramData\InjezlyCafe`) مع صلاحية `Users: full`.
   - تمرير إعادة التوجيه `*>>` من Inno Setup إلى `pg_ctl.exe` يعلّق التثبيت بسبب توارث المقبض؛ اعتمد `Start-Process` أو التهيئة الصامتة من التطبيق نفسه.
2. **قواعد بيانات واختبارات `SQLx`:**
   - فهرس تفرد `users.username` جزئي (`WHERE deleted_at IS NULL`)؛ اكتب `ON CONFLICT (username) WHERE deleted_at IS NULL` في أي `UPSERT` أو بذرة اختبارية.
   - الدالة `log_activity` تأخذ **5** معاملات: `(pool, user_id, action, details, ip)`.
   - عزل اختبارات التكامل بـ PostgreSQL Advisory Locks لمنع تضارب إعادة التهيئة المتوازية.
3. **جداول IIDS (`DataTable.tsx` + `base.css`):**
   - `<td>` و`<th>` يجب أن يظلا `display: table-cell` دائماً؛ تغليف القيم الرقمية بـ `<span className="ids-num">` يكون **داخل** `<td>` لا عليه.

---

## 6. بروتوكول التشغيل لنماذج الذكاء الاصطناعي (`AI Agent Protocol`)

عند تكليف أي نموذج ذكاء اصطناعي جديد بمهمة في هذا المشروع، يجب عليه:
1. قراءة [`AGENTS.md`](../AGENTS.md) و[`PROGRESS.md`](PROGRESS.md) و[`UPDATES_AND_RELEASES.md`](UPDATES_AND_RELEASES.md) في أول جولة.
2. فحص الكود والملفات ذات الصلة وتحديد نطاق التأثير (`non-regression-verification`) أولاً قبل اقتراح أو تنفيذ تعديل.
3. تفعيل المهارات المناسبة من `.agents/skills/` واستشارة `Context7` عند التعامل مع APIs أو ترقيات مكتبات.
4. اتباع الخطوات الـ 8 دون تجاوز `GitHub Issue` أو بوابة الأمان/الضغط أو `CI` الرباعي أو قاعدة `Beta-First`.
5. الإبلاغ بدقة عما تم التحقق منه فعلياً فقط، وإرفاق روابط الملفات والأرقام الحقيقية من مخرجات الأدوات.
