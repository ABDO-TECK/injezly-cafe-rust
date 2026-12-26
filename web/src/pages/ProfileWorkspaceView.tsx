import { useCallback, useEffect, useState, type FormEvent } from 'react';
import {
  Alert,
  Badge,
  Button,
  DataTable,
  Input,
  Surface,
  useToast,
  type TableColumn,
} from '../components/iids';
import {
  apiClient,
  ApiError,
  type ProfileActivityRow,
  type UserProfilePayload,
  type UserRole,
} from '../lib/api';
import { useAuth } from '../lib/auth';
import { useI18n } from '../lib/i18n';
import { useRealtimeReload } from '../lib/realtime';

function roleLabel(role: UserRole, t: (ar: string, en: string) => string): string {
  switch (role) {
    case 'owner':
      return t('المالك', 'Owner');
    case 'branch_manager':
      return t('مدير الفرع', 'Branch Manager');
    case 'cashier':
      return t('كاشير', 'Cashier');
    case 'waiter':
      return t('نادل', 'Waiter');
    case 'employee':
      return t('باريستا', 'Barista');
  }
}

export function ProfileWorkspaceView() {
  const { t, lang } = useI18n();
  const { refreshBootstrap } = useAuth();
  const { pushToast } = useToast();

  const [profile, setProfile] = useState<UserProfilePayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [phone, setPhone] = useState('');
  const [savingInfo, setSavingInfo] = useState(false);

  const [currentPassword, setCurrentPassword] = useState('');
  const [newPassword, setNewPassword] = useState('');
  const [confirmPassword, setConfirmPassword] = useState('');
  const [savingPassword, setSavingPassword] = useState(false);

  const loadProfile = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await apiClient.getUserProfile();
      setProfile(data);
      setName(data.name);
      setEmail(data.email);
      setPhone(data.phone ?? '');
    } catch (err) {
      setError(err instanceof ApiError ? err.message : t('تعذر تحميل الملف الشخصي', 'Failed to load profile'));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    void loadProfile();
  }, [loadProfile]);

  useRealtimeReload(
    (ev) => ev.event === 'profile_updated' || ev.event === 'user_updated',
    () => {
      void apiClient
        .getUserProfile()
        .then((data) => setProfile(data))
        .catch(() => {});
    },
    150,
  );

  async function handleSaveInfo(e: FormEvent) {
    e.preventDefault();
    if (!name.trim()) {
      pushToast(t('الاسم الكامل مطلوب', 'Full name is required'), 'warn');
      return;
    }
    setSavingInfo(true);
    try {
      const updated = await apiClient.updateUserProfile({
        name: name.trim(),
        email: email.trim(),
        phone: phone.trim() || undefined,
      });
      setProfile(updated);
      pushToast(t('تم تحديث بيانات الحساب بنجاح', 'Profile updated'), 'good');
      await refreshBootstrap();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر حفظ البيانات', 'Save failed'), 'bad');
    } finally {
      setSavingInfo(false);
    }
  }

  async function handleChangePassword(e: FormEvent) {
    e.preventDefault();
    if (newPassword.length < 4) {
      pushToast(t('كلمة المرور الجديدة يجب أن تكون 4 أحرف أو أرقام على الأقل', 'New password must be at least 4 characters'), 'warn');
      return;
    }
    if (newPassword !== confirmPassword) {
      pushToast(t('تأكيد كلمة المرور غير متطابق', 'Password confirmation does not match'), 'warn');
      return;
    }
    setSavingPassword(true);
    try {
      await apiClient.changeUserPassword({
        current_password: currentPassword,
        new_password: newPassword,
      });
      setCurrentPassword('');
      setNewPassword('');
      setConfirmPassword('');
      pushToast(t('تم تغيير كلمة المرور بنجاح', 'Password changed'), 'good');
      await loadProfile();
    } catch (err) {
      pushToast(err instanceof ApiError ? err.message : t('تعذر تغيير كلمة المرور', 'Password update failed'), 'bad');
    } finally {
      setSavingPassword(false);
    }
  }

  const activityCols: TableColumn<ProfileActivityRow>[] = [
    {
      key: 'action',
      header: t('الإجراء', 'Action'),
      render: (row) => {
        const mapped =
          row.action === 'login'
            ? t('تسجيل دخول', 'Login')
            : row.action === 'logout'
              ? t('تسجيل خروج', 'Logout')
              : row.action === 'profile_update'
                ? t('تحديث الملف الشخصي', 'Profile Update')
                : row.action === 'password_change'
                  ? t('تغيير كلمة المرور', 'Password Change')
                  : row.action;
        return <Badge tone="info">{mapped}</Badge>;
      },
    },
    {
      key: 'details',
      header: t('التفاصيل', 'Details'),
      render: (row) => <span>{row.details ?? '—'}</span>,
    },
    {
      key: 'created_at',
      header: t('الوقت', 'Timestamp'),
      numeric: true,
      render: (row) => new Date(row.created_at).toLocaleString(lang === 'ar' ? 'ar-EG' : 'en-US'),
    },
  ];

  return (
    <div style={{ display: 'grid', gap: 16 }}>
      {error && (
        <Alert tone="bad" title={t('خطأ', 'Error')}>
          {error}
        </Alert>
      )}

      {profile && (
        <Surface
          title={t('بيانات الحساب والصلاحية', 'Account Overview')}
          action={
            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
              <Badge tone="good">{roleLabel(profile.role, t)}</Badge>
              {profile.branch_name && <Badge tone="neutral">{profile.branch_name}</Badge>}
            </div>
          }
        >
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 20, fontSize: 13 }}>
            <div>
              <span style={{ color: 'var(--ids-muted)' }}>{t('اسم المستخدم:', 'Username:')}</span>{' '}
              <strong className="ids-num">{profile.username}</strong>
            </div>
            <div>
              <span style={{ color: 'var(--ids-muted)' }}>{t('البريد:', 'Email:')}</span>{' '}
              <strong>{profile.email}</strong>
            </div>
            <div>
              <span style={{ color: 'var(--ids-muted)' }}>{t('الهاتف:', 'Phone:')}</span>{' '}
              <strong className="ids-num">{profile.phone ?? '—'}</strong>
            </div>
          </div>
        </Surface>
      )}

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(300px, 1fr))', gap: 16 }}>
        <Surface title={t('تعديل المعلومات الشخصية', 'Update Personal Info')}>
          <form onSubmit={handleSaveInfo} style={{ display: 'grid', gap: 12 }}>
            <Input
              label={t('الاسم الكامل', 'Full Name')}
              leadingIcon="users"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t('أدخل الاسم الكامل', 'Enter full name')}
              required
            />
            <Input
              label={t('البريد الإلكتروني', 'Email')}
              leadingIcon="globe"
              type="email"
              dir="ltr"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              placeholder="name@example.com"
              required
            />
            <Input
              label={t('رقم الهاتف', 'Phone')}
              leadingIcon="phone"
              dir="ltr"
              mono
              value={phone}
              onChange={(e) => setPhone(e.target.value)}
              placeholder="010..."
            />
            <div>
              <Button type="submit" variant="primary" disabled={savingInfo || loading}>
                {savingInfo ? t('جاري الحفظ...', 'Saving...') : t('حفظ التعديلات', 'Save Changes')}
              </Button>
            </div>
          </form>
        </Surface>

        <Surface title={t('تغيير كلمة المرور', 'Change Password')}>
          <form onSubmit={handleChangePassword} style={{ display: 'grid', gap: 12 }}>
            <Input
              label={t('كلمة المرور الحالية', 'Current Password')}
              leadingIcon="key"
              type="password"
              dir="ltr"
              value={currentPassword}
              onChange={(e) => setCurrentPassword(e.target.value)}
              placeholder="••••••••"
              required
            />
            <Input
              label={t('كلمة المرور الجديدة', 'New Password')}
              leadingIcon="key"
              type="password"
              dir="ltr"
              minLength={4}
              value={newPassword}
              onChange={(e) => setNewPassword(e.target.value)}
              placeholder={t('4 أحرف أو أرقام على الأقل', 'At least 4 characters')}
              required
            />
            <Input
              label={t('تأكيد كلمة المرور الجديدة', 'Confirm New Password')}
              leadingIcon="check"
              type="password"
              dir="ltr"
              minLength={4}
              value={confirmPassword}
              onChange={(e) => setConfirmPassword(e.target.value)}
              placeholder={t('أعد إدخال كلمة المرور', 'Repeat new password')}
              required
            />
            <div>
              <Button type="submit" variant="secondary" disabled={savingPassword || loading}>
                {savingPassword ? t('جاري التحديث...', 'Updating...') : t('تحديث كلمة المرور', 'Update Password')}
              </Button>
            </div>
          </form>
        </Surface>
      </div>

      <Surface title={t('سجل نشاطي الأخير', 'My Recent Activity')}>
        <DataTable
          columns={activityCols}
          rows={profile?.recent_activities ?? []}
          rowKey={(r) => String(r.id)}
          loading={loading}
          emptyTitle={t('لا يوجد نشاط مسجل بعد', 'No activity recorded yet')}
        />
      </Surface>
    </div>
  );
}
