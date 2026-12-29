import type { ReactNode, SVGProps } from 'react';

export type IconName =
  | 'pos'
  | 'orders'
  | 'kitchen'
  | 'shift'
  | 'settings'
  | 'store'
  | 'search'
  | 'all'
  | 'coffee'
  | 'cold'
  | 'food'
  | 'dessert'
  | 'plus'
  | 'minus'
  | 'trash'
  | 'dine'
  | 'bag'
  | 'delivery'
  | 'table'
  | 'arrow'
  | 'pause'
  | 'send'
  | 'lock'
  | 'cash'
  | 'card'
  | 'logout'
  | 'key'
  | 'shield'
  | 'alert'
  | 'check'
  | 'globe'
  | 'users'
  | 'refresh'
  | 'copy'
  | 'eye'
  | 'eyeOff'
  | 'layers'
  | 'printer'
  | 'download'
  | 'close'
  | 'menu'
  | 'upload'
  | 'phone'
  | 'edit'
  | 'sun'
  | 'moon'
  | 'bell'
  | 'camera'
  | 'sparkles';

const ICON_PATHS: Record<IconName, ReactNode> = {
  pos: (
    <>
      <rect x="3" y="3" width="18" height="18" rx="2" />
      <path d="M3 9h18M9 9v12M14 13h3M14 17h3" />
    </>
  ),
  orders: (
    <>
      <path d="M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6" />
    </>
  ),
  kitchen: (
    <>
      <path d="M4 13h16M6 13v7h12v-7M5 13a5 5 0 0 1 2-9 5 5 0 0 1 10 0 5 5 0 0 1 2 9M9 16v1m6-1v1" />
    </>
  ),
  shift: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 7v5l3 2" />
    </>
  ),
  settings: (
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2" />
    </>
  ),
  store: (
    <>
      <path d="M3 9l2-5h14l2 5v3a3 3 0 0 1-3 3 3 3 0 0 1-3-3 3 3 0 0 1-6 0 3 3 0 0 1-6 0zM5 15v6h14v-6M9 21v-5h6v5" />
    </>
  ),
  search: (
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="m16 16 4 4" />
    </>
  ),
  all: (
    <>
      <rect x="3" y="3" width="7" height="7" rx="1" />
      <rect x="14" y="3" width="7" height="7" rx="1" />
      <rect x="3" y="14" width="7" height="7" rx="1" />
      <rect x="14" y="14" width="7" height="7" rx="1" />
    </>
  ),
  coffee: (
    <>
      <path d="M4 8h12v6a6 6 0 0 1-12 0zM16 9h2a3 3 0 0 1 0 6h-2M3 21h17M8 3v2m5-2v2" />
    </>
  ),
  cold: (
    <>
      <path d="M6 7h12l-2 14H8zM5 7h14M14 7l2-5h4M9 12l2 2 2-2 2 2" />
    </>
  ),
  food: (
    <>
      <path d="M3 13l9-9 9 9zM3 13v3h18v-3M4 19h16M9 10h.1M14 10h.1" />
    </>
  ),
  dessert: (
    <>
      <path d="M4 11l14-6 3 6v9H4zM4 11h17M4 15h17M12 7V4" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  minus: <path d="M5 12h14" />,
  trash: (
    <>
      <path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7" />
    </>
  ),
  dine: (
    <>
      <path d="M4 3v7c0 3 6 3 6 0V3M7 3v18M17 3c-4 4-4 10 0 10h2V3zM19 13v8" />
    </>
  ),
  bag: (
    <>
      <path d="M5 7h14l2 14H3zM9 7V5a3 3 0 0 1 6 0v2" />
    </>
  ),
  delivery: (
    <>
      <path d="M3 6h12v11H3zM15 10h3l3 4v3h-6M7 20a2 2 0 1 0 0-4 2 2 0 0 0 0 4m11 0a2 2 0 1 0 0-4 2 2 0 0 0 0 4" />
    </>
  ),
  table: <path d="M3 8h18v4H3zM5 12v8m14-8v8" />,
  arrow: <path d="M4 12h15m-6-6 6 6-6 6" />,
  pause: <path d="M9 5H6v14h3zM18 5h-3v14h3z" />,
  send: <path d="m3 3 18 9-18 9 4-9zM7 12h14" />,
  lock: (
    <>
      <rect x="5" y="10" width="14" height="11" rx="2" />
      <path d="M8 10V7a4 4 0 0 1 8 0v3" />
    </>
  ),
  cash: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <circle cx="12" cy="12" r="3" />
      <path d="M6 9h1m10 6h1" />
    </>
  ),
  card: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M3 10h18M7 15h4" />
    </>
  ),
  logout: (
    <>
      <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
      <path d="M16 17l5-5-5-5M21 12H9" />
    </>
  ),
  key: (
    <>
      <circle cx="7.5" cy="15.5" r="4.5" />
      <path d="m21 2-9.6 9.6M15.5 7.5l3 3L22 7l-3-3" />
    </>
  ),
  shield: <path d="M12 2 4 5v6c0 5.5 3.4 10.6 8 12 4.6-1.4 8-6.5 8-12V5z" />,
  alert: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 8v5M12 16h.01" />
    </>
  ),
  check: <path d="m5 12 5 5L20 7" />,
  globe: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" />
    </>
  ),
  users: (
    <>
      <circle cx="9" cy="7" r="4" />
      <path d="M2 21v-2a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v2" />
      <path d="M17 11a3 3 0 1 0 0-6M22 21v-2a4 4 0 0 0-3-3.8" />
    </>
  ),
  refresh: (
    <>
      <path d="M21 12a9 9 0 1 1-2.64-6.36" />
      <path d="M21 3v6h-6" />
    </>
  ),
  copy: (
    <>
      <rect x="9" y="9" width="12" height="12" rx="2" />
      <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
    </>
  ),
  eye: (
    <>
      <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7z" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
  eyeOff: (
    <>
      <path d="m3 3 18 18" />
      <path d="M10.6 10.6a2 2 0 0 0 2.8 2.8" />
      <path d="M9.4 5.1A10.6 10.6 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.3 4.3M6.6 6.6A16.5 16.5 0 0 0 2 12s3.5 7 10 7c1.4 0 2.7-.3 3.9-.8" />
    </>
  ),
  layers: (
    <>
      <path d="m12 2 9 5-9 5-9-5z" />
      <path d="m3 12 9 5 9-5M3 17l9 5 9-5" />
    </>
  ),
  printer: (
    <>
      <path d="M6 9V3h12v6" />
      <path d="M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2" />
      <rect x="6" y="14" width="12" height="8" rx="1" />
    </>
  ),
  download: (
    <>
      <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
    </>
  ),
  close: (
    <>
      <path d="M6 6l12 12M18 6L6 18" />
    </>
  ),
  menu: (
    <>
      <path d="M4 6h16M4 12h16M4 18h16" />
    </>
  ),
  upload: (
    <>
      <path d="M12 15V3m0 0-4 4m4-4 4 4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
    </>
  ),
  phone: (
    <>
      <path d="M22 16.9v3a2 2 0 0 1-2.2 2A19.8 19.8 0 0 1 11.2 18.8 19.5 19.5 0 0 1 5.2 12.8 19.8 19.8 0 0 1 2.1 4.2 2 2 0 0 1 4.1 2h3a2 2 0 0 1 2 1.7c.1 1 .4 2 .7 2.9a2 2 0 0 1-.4 2.1L8.1 10a16 16 0 0 0 5.9 5.9l1.3-1.3a2 2 0 0 1 2.1-.4c.9.3 1.9.6 2.9.7a2 2 0 0 1 1.7 2z" />
    </>
  ),
  edit: (
    <>
      <path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z" />
    </>
  ),
  sun: (
    <>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" />
    </>
  ),
  moon: (
    <>
      <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
    </>
  ),
  bell: (
    <>
      <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9M13.73 21a2 2 0 0 1-3.46 0" />
    </>
  ),
  camera: (
    <>
      <path d="M4 7h3l2-2h6l2 2h3a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2z" />
      <circle cx="12" cy="13" r="3.5" />
    </>
  ),
  sparkles: (
    <>
      <path d="m12 3 1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3z" />
      <path d="M19 3v4M17 5h4M5 17v4M3 19h4" />
    </>
  ),
};

export interface IconProps extends SVGProps<SVGSVGElement> {
  name: IconName;
  size?: number;
}

export function Icon({ name, size = 18, className, ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      aria-hidden="true"
      className={className ? `ids-icon ${className}` : 'ids-icon'}
      {...rest}
    >
      {ICON_PATHS[name]}
    </svg>
  );
}

export function BrandMark({ size = 36 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
      <rect width="32" height="32" rx="7" fill="#FF783E" />
      <path
        fill="none"
        stroke="#171211"
        strokeWidth="2.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        d="M8 10h13v10a6.5 6.5 0 0 1-13 0zM21 12h3a3 3 0 0 1 0 6h-3M6 27h19M14 3l-3 5h6l-3 5"
      />
    </svg>
  );
}
