---
name: تقرير عطل (Bug Report)
about: توثيق خطأ برمجي أو واجهة قبل حله وإصداره على قناة Beta أولاً
title: "[Bug]: "
labels: bug
---

## 1. ملخص المشكلة (Summary)
<!-- وصف واضح ومختصر لما يحدث وما يُفترض أن يحدث -->

## 2. البيئة والحساب المتأثر (Environment & Role)
- **الإصدار الحالي (Version):** `v0.2.0-beta.X`
- **القناة (Channel):** `beta` / `stable`
- **الدور / الصفحة (Role & Page):** (مثال: المالك ← القائمة ← الفئات المركزية)
- **اللغة / الاتجاه:** العربية (`RTL`) / الإنجليزية (`LTR`)

## 3. خطوات إعادة الإنتاج (Reproduction Steps)
1. ...
2. ...

## 4. السبب الجذري الموثق (Root Cause Analysis)
<!-- يملؤه المطور أو نموذج AI بعد الفحص -->
- **الملف / السطر:**
- **السبب:**

## 5. خطة الحل والتحقق (Fix & Verification Plan)
- [ ] إصلاح الكود مع مراعاة `RTL` و`LTR` وجميع الأدوار
- [ ] إضافة / تحديث اختبار تلقائي (Rust أو TypeScript)
- [ ] نجاح `npm run typecheck && npm run build` ونجاح GitHub `CI` بالكامل
- [ ] إطلاق نسخة **`beta`** أولاً (`vX.Y.Z-beta.N`) مع `.injzpatch` + `app-files.zip` + `Setup.exe`
- [ ] التحقق الفعلي على قناة `beta` وتحديث `docs/PROGRESS.md`
