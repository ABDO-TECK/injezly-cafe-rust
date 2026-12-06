---
name: ميزة جديدة (Feature Request)
about: توثيق ميزة جديدة أو تحسين قبل التنفيذ والإطلاق على قناة Beta أولاً
title: "[Feature]: "
labels: enhancement
---

## 1. الهدف من الميزة (Goal)
<!-- وصف واضح للميزة المطلوبة وقيمتها التشغيلية -->

## 2. النطاق الفني (Technical Scope)
- **قاعدة البيانات (`crates/cafe-db` / Migrations):**
- **المنطق والـ API (`crates/cafe-domain`, `crates/cafe-api`):**
- **الواجهة (`web/` - IIDS v1.0 RTL/LTR):**
- **المثبّت / المحدّث (`installer/`, `crates/cafe-updater`):**

## 3. معايير القبول والاختبار (Acceptance Criteria)
- [ ] اختبار التكامل / الوحدة يغطي المسارات الجديدة وصلاحيات RBAC وعزل الفروع
- [ ] التحقق من الواجهة باللغتين العربية (`RTL`) والإنجليزية (`LTR`)
- [ ] نجاح `npm run typecheck && npm run build` ونجاح GitHub `CI` بالكامل
- [ ] نشر الميزة على قناة **`beta`** أولاً (`vX.Y.Z-beta.N`) مع `.injzpatch` + `Setup.exe`
- [ ] بعد الاعتماد الفعلي على `beta`: تجهيز الترقية إلى `stable` وتحديث `docs/PROGRESS.md`
