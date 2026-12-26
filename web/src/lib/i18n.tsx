import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';
import type { UserRole } from './api';
import { useGlobalNumeralObserver, type NumeralSystem } from './numerals';

export type Lang = 'ar' | 'en';

interface I18nContextValue {
  lang: Lang;
  isAr: boolean;
  numeralSystem: NumeralSystem;
  setNumeralSystem: (next: NumeralSystem) => void;
  setLang: (next: Lang) => void;
  toggleLang: () => void;
  t: (ar: string, en: string) => string;
  roleLabel: (role: UserRole) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);
const LANG_STORAGE_KEY = 'injezly_lang';
const NUMERAL_STORAGE_KEY = 'injezly_numeral_system';

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(() => {
    const saved = window.localStorage.getItem(LANG_STORAGE_KEY);
    return saved === 'en' ? 'en' : 'ar';
  });
  const [numeralSystem, setNumeralSystemState] = useState<NumeralSystem>(() => {
    const saved = window.localStorage.getItem(NUMERAL_STORAGE_KEY);
    return saved === 'arabic_indic' ? 'arabic_indic' : 'western';
  });

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    window.localStorage.setItem(LANG_STORAGE_KEY, lang);
  }, [lang]);

  useEffect(() => {
    window.localStorage.setItem(NUMERAL_STORAGE_KEY, numeralSystem);
  }, [numeralSystem]);

  useGlobalNumeralObserver(numeralSystem);

  const setNumeralSystem = (next: NumeralSystem) => {
    setNumeralSystemState(next === 'arabic_indic' ? 'arabic_indic' : 'western');
  };
  const setLang = (next: Lang) => setLangState(next);
  const toggleLang = () => setLangState((prev) => (prev === 'ar' ? 'en' : 'ar'));
  const t = (ar: string, en: string) => (lang === 'ar' ? ar : en);

  const roleLabel = (role: UserRole): string => {
    switch (role) {
      case 'owner':
        return t('المالك', 'Owner');
      case 'branch_manager':
        return t('مدير فرع', 'Branch Manager');
      case 'cashier':
        return t('كاشير', 'Cashier');
      case 'waiter':
        return t('نادل', 'Waiter');
      case 'employee':
        return t('باريستا', 'Barista');
    }
  };

  return (
    <I18nContext.Provider
      value={{
        lang,
        isAr: lang === 'ar',
        numeralSystem,
        setNumeralSystem,
        setLang,
        toggleLang,
        t,
        roleLabel,
      }}
    >
      {children}
    </I18nContext.Provider>
  );
}

export function useI18n() {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error('useI18n must be used within I18nProvider');
  }
  return ctx;
}
