'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';

const links = [
  { label: 'MERCURY', href: '/', mark: true },
  { label: 'Launch App', href: '/app' },
  { label: 'Docs', href: '/docs' },
  { label: 'MCP', href: '/mcp' },
];

const GITHUB_URL = 'https://github.com/Samer-Gassouma/avaxcrew';

export default function TopNav() {
  const pathname = usePathname();
  return (
    <header className="topnav">
      <div className="topnav-inner">
        <div className="topnav-links">
          {links.map((link) => {
            const active = link.href === '/' ? pathname === '/' : pathname.startsWith(link.href);
            return (
              <Link
                key={link.href}
                href={link.href}
                className={
                  (link.mark ? 'topnav-brand' : 'topnav-link') + (active ? ' is-active' : '')
                }
                aria-current={active ? 'page' : undefined}
              >
                {link.mark && (
                  <svg viewBox="0 0 36 28" aria-hidden="true">
                    <path fill="#E84142" d="M0 26 11 2h7L7 26zm11 0L22 2h7L18 26zm11 0 8-17 6 17z" />
                  </svg>
                )}
                {link.label}
              </Link>
            );
          })}
        </div>
        <a
          className="topnav-github"
          href={GITHUB_URL}
          target="_blank"
          rel="noreferrer"
          aria-label="MERCURY on GitHub"
        >
          <svg viewBox="0 0 24 24" aria-hidden="true" fill="currentColor">
            <path d="M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.37-3.88-1.37-.53-1.33-1.28-1.69-1.28-1.69-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.71 1.26 3.37.96.1-.75.4-1.26.73-1.55-2.56-.29-5.25-1.28-5.25-5.68 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.78 0c2.2-1.49 3.16-1.18 3.16-1.18.63 1.59.24 2.76.12 3.05.74.81 1.18 1.83 1.18 3.09 0 4.41-2.69 5.38-5.26 5.67.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .5Z" />
          </svg>
          <span>GitHub</span>
        </a>
      </div>
    </header>
  );
}
