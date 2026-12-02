export type UserRole = 'owner' | 'branch_manager' | 'employee' | 'cashier' | 'waiter';

export interface AuthUser {
  id: number;
  username: string;
  name: string;
  email: string;
  role: UserRole;
  branch_id: number | null;
  branch_name: string | null;
}

export interface BranchSummary {
  id: number;
  name: string;
  address: string;
  phone: string | null;
}

export interface HealthPayload {
  status: string;
  service: string;
  version: string;
  engine: string;
  database: string;
}

export interface ActivationStatusPayload {
  activated: boolean;
  processor_id: string;
  hdd_id: string;
}

export interface LoginPayload {
  user: AuthUser;
  token: string;
  redirect_path: string;
}

export interface MePayload {
  user: AuthUser;
  redirect_path: string;
}

export interface BranchesPayload {
  branches: BranchSummary[];
  assigned_branch_id: number | null;
}

export interface OwnerPingPayload {
  ok: boolean;
  role: string;
}

export interface BranchScopePayload {
  ok: boolean;
  branch_id: number;
  role: UserRole;
}

export class ApiError extends Error {
  status: number;
  code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

const TOKEN_STORAGE_KEY = 'injezly_token';
const API_BASE_STORAGE_KEY = 'injezly_api_base';

export function isTauriRuntime(): boolean {
  if (typeof window === 'undefined') return false;
  return (
    '__TAURI_INTERNALS__' in window ||
    window.location.protocol === 'tauri:' ||
    window.location.hostname === 'tauri.localhost'
  );
}

export function getApiBaseUrl(): string {
  const custom = window.localStorage.getItem(API_BASE_STORAGE_KEY)?.trim();
  if (custom) {
    return custom.replace(/\/+$/, '');
  }
  return isTauriRuntime() ? 'http://127.0.0.1:8080' : '';
}

export function setApiBaseUrl(url: string): void {
  const normalized = url.trim().replace(/\/+$/, '');
  if (normalized) {
    window.localStorage.setItem(API_BASE_STORAGE_KEY, normalized);
  } else {
    window.localStorage.removeItem(API_BASE_STORAGE_KEY);
  }
}

export function getStoredToken(): string | null {
  return window.sessionStorage.getItem(TOKEN_STORAGE_KEY);
}

export function setStoredToken(token: string | null): void {
  if (token) {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, token);
  } else {
    window.sessionStorage.removeItem(TOKEN_STORAGE_KEY);
  }
}

async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const baseUrl = getApiBaseUrl();
  const headers = new Headers(init.headers);
  if (!headers.has('Content-Type') && init.body) {
    headers.set('Content-Type', 'application/json');
  }

  const token = getStoredToken();
  if (token && !headers.has('Authorization')) {
    headers.set('Authorization', `Bearer ${token}`);
  }

  let response: Response;
  try {
    response = await fetch(`${baseUrl}${path}`, {
      ...init,
      headers,
      credentials: 'include',
    });
  } catch {
    throw new ApiError(0, 'network_error', 'تعذر الاتصال بخادم Rust المحلي.');
  }

  if (!response.ok) {
    let code = 'http_error';
    let message = `HTTP ${response.status}`;
    try {
      const errBody = (await response.json()) as { error?: string; message?: string };
      if (errBody.error) code = errBody.error;
      if (errBody.message) message = errBody.message;
    } catch {
      // keep fallback HTTP error
    }
    throw new ApiError(response.status, code, message);
  }

  return (await response.json()) as T;
}

export const apiClient = {
  getHealth: () => apiFetch<HealthPayload>('/api/v1/health'),
  getActivationStatus: () => apiFetch<ActivationStatusPayload>('/api/v1/system/activation'),
  postActivate: (serialKey: string) =>
    apiFetch<ActivationStatusPayload>('/api/v1/system/activation', {
      method: 'POST',
      body: JSON.stringify({ serial_key: serialKey }),
    }),
  postLogin: (username: string, password: string) =>
    apiFetch<LoginPayload>('/api/v1/auth/login', {
      method: 'POST',
      body: JSON.stringify({ username, password }),
    }),
  postLogout: () => apiFetch<{ success: boolean }>('/api/v1/auth/logout', { method: 'POST' }),
  getMe: () => apiFetch<MePayload>('/api/v1/auth/me'),
  getBranches: () => apiFetch<BranchesPayload>('/api/v1/branches'),
  getOwnerPing: () => apiFetch<OwnerPingPayload>('/api/v1/owner/ping'),
  getBranchScopeCheck: () => apiFetch<BranchScopePayload>('/api/v1/branch/scope-check'),
};
