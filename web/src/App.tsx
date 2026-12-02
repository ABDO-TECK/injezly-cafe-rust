import { useAuth } from './lib/auth';
import { ActivationPage } from './pages/ActivationPage';
import { ClockTamperedPage } from './pages/ClockTamperedPage';
import { ConnectionStatusPage } from './pages/ConnectionStatusPage';
import { LoginPage } from './pages/LoginPage';
import { RoleWorkspacePage } from './pages/RoleWorkspacePage';

export function App() {
  const { phase } = useAuth();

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
