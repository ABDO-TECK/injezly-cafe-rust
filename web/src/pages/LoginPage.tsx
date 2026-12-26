import { useState, type FormEvent } from 'react';
import { Alert, Badge, BrandMark, Button, Icon, Input } from '../components/iids';
import { ApiError } from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';
import { useTheme } from '../lib/theme';

export function LoginPage() {
  const { login, refreshBootstrap } = useAuth();
  const { lang, toggleLang, t } = useI18n();
  const { theme, toggleTheme } = useTheme();

  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<{ code: string; message: string } | null>(null);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);

    if (!username.trim() || !password) {
      setError({
        code: 'validation_error',
        message: t('يرجى إدخال اسم المستخدم وكلمة المرور.', 'Username and password are required.'),
      });
      return;
    }

    setSubmitting(true);
    try {
      await login(username.trim(), password);
    } catch (err) {
      if (err instanceof ApiError) {
        if (err.code === 'system_not_activated' || err.code === 'clock_tampered') {
          await refreshBootstrap();
          return;
        }
        setError({ code: err.code, message: err.message });
      } else {
        setError({
          code: 'unknown_error',
          message: t('تعذر إتمام تسجيل الدخول. حاول مجدداً.', 'Could not complete sign in. Try again.'),
        });
      }
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="ids-auth-stage">
      <header className="ids-auth-topbar">
        <div className="ids-brand">
          <BrandMark size={34} />
          <div>
            <div className="ids-wordmark">
              {lang === 'ar' ? (
                <>إنجزلي<b>.</b> كافيه</>
              ) : (
                <>injezly<b>.</b> cafe</>
              )}
            </div>
            <div className="ids-eyebrow">
              {t('نقطة البيع والإدارة الصناعية', 'INDUSTRIAL CAFE POS')}
            </div>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <Button
            variant="secondary"
            size="compact"
            icon={theme === 'light' ? 'moon' : 'sun'}
            onClick={toggleTheme}
          >
            {theme === 'light' ? t('داكن', 'Dark') : t('فاتح', 'Light')}
          </Button>
          <Button variant="secondary" size="compact" icon="globe" onClick={toggleLang}>
            {lang === 'ar' ? 'English' : 'العربية'}
          </Button>
        </div>
      </header>

      <main className="ids-auth-center">
        <section className="ids-auth-card" aria-labelledby="login-heading">
          <header className="ids-auth-header">
            <div>
              <div className="ids-eyebrow">{t('بوابة الموظفين', 'OPERATOR SIGN IN')}</div>
              <h1 id="login-heading">{t('تسجيل الدخول إلى النظام', 'Sign in to Terminal')}</h1>
            </div>
            <Badge tone="accent" mono>
              v0.2.0-beta.34
            </Badge>
          </header>

          <form className="ids-auth-body" onSubmit={(e) => void handleSubmit(e)}>
            {error && (
              <Alert
                tone={error.code === 'too_many_requests' ? 'warn' : 'bad'}
                title={
                  error.code === 'too_many_requests'
                    ? t('تم حظر المحاولات مؤقتاً', 'Rate Limit Active')
                    : t('تعذر تسجيل الدخول', 'Sign In Failed')
                }
              >
                {error.message}
              </Alert>
            )}

            <Input
              label={t('اسم المستخدم', 'Username')}
              name="username"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              leadingIcon="users"
              dir="ltr"
              autoComplete="username"
              autoFocus
              placeholder={t('اسم المستخدم', 'admin')}
              disabled={submitting}
            />

            <Input
              label={t('كلمة المرور', 'Password')}
              name="password"
              type={showPassword ? 'text' : 'password'}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              leadingIcon="lock"
              dir="ltr"
              autoComplete="current-password"
              placeholder="••••••••"
              disabled={submitting}
              trailingAction={
                <button
                  type="button"
                  className="ids-input-action"
                  onClick={() => setShowPassword((prev) => !prev)}
                  aria-label={
                    showPassword
                      ? t('إخفاء كلمة المرور', 'Hide password')
                      : t('إظهار كلمة المرور', 'Show password')
                  }
                >
                  <Icon name={showPassword ? 'eyeOff' : 'eye'} size={16} />
                </button>
              }
            />

            <Button
              type="submit"
              variant="primary"
              size="touch"
              icon="arrow"
              loading={submitting}
              fullWidth
            >
              {t('دخول', 'Sign In')}
            </Button>
          </form>

          <footer className="ids-auth-footer">
            <span>{t('نظام إنجزلي لإدارة الكافيهات والمطاعم', 'Injezly Cafe POS System')}</span>
            <span className="ids-num">{new Date().getFullYear()}</span>
          </footer>
        </section>
      </main>
    </div>
  );
}
