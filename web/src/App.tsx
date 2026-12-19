import { useEffect } from 'react';
import { ErrorBoundary } from './components/ErrorBoundary';
import { useAuth } from './lib/auth';
import { installGlobalErrorCapture } from './lib/diagnostics';
import { ActivationPage } from './pages/ActivationPage';
import { ClockTamperedPage } from './pages/ClockTamperedPage';
import { ConnectionStatusPage } from './pages/ConnectionStatusPage';
import { LoginPage } from './pages/LoginPage';
import { RoleWorkspacePage } from './pages/RoleWorkspacePage';

function AppInner() {
  const { phase } = useAuth();

  useEffect(() => {
    installGlobalErrorCapture();
  }, []);

  switch (phase) {
    case 'booting':
    case 'offline':
    case 'db_unconfigured':
      return <ConnectionStatusPage />;
    case 'needs_activation':
      return <ActivationPage />;
    case 'clock_tampered':
      return <ClockTamperedPage />;
    case 'unauthenticated':
      return <LoginPage />;
    case 'authenticated':
      return <RoleWorkspacePage />;
  }
}

export function App() {
  return (
    <ErrorBoundary>
      <AppInner />
    </ErrorBoundary>
  );
}
