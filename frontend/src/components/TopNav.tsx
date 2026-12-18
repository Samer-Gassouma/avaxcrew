'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';

const links = [
  { href: '/', label: 'Live App' },
  { href: '/landing', label: 'Overview' },
  { href: '/docs', label: 'Docs' },
  { href: '/mcp', label: 'MCP' },
];

export default function TopNav() {
  const pathname = usePathname();

  const isActive = (href: string) =>
    href === '/' ? pathname === '/' : pathname === href || pathname.startsWith(href + '/');

  return (
    <div className="mercury-topnav">
      <style>{`
        .mercury-topnav {
          position: sticky;
          top: 0;
          z-index: 50;
          border-bottom: 1px solid #ffffff14;
          background: rgba(9, 9, 11, 0.82);
          backdrop-filter: blur(14px);
          -webkit-backdrop-filter: blur(14px);
          font-family: system-ui, sans-serif;
        }
        .mercury-topnav .mnav-inner {
          width: min(1360px, 93%);
          margin: 0 auto;
          min-height: 58px;
          display: flex;
          align-items: center;
          gap: 22px;
          font-size: 12px;
        }
        .mercury-topnav a.mnav-brand {
          display: inline-flex;
          align-items: center;
          gap: 9px;
          margin-right: auto;
          padding: 0;
          background: none;
          color: #fafafa;
          text-decoration: none;
          letter-spacing: 2px;
          font-weight: 750;
          font-size: 15px;
        }
        .mercury-topnav a.mnav-brand:hover {
          background: none;
          color: #fafafa;
        }
        .mercury-topnav .mnav-badge {
          display: inline-flex;
          align-items: center;
          justify-content: center;
          width: 26px;
          height: 26px;
          border-radius: 7px;
          border: 1px solid #5bf3c655;
          background: #5bf3c614;
          color: #5bf3c6;
          font-size: 13px;
          font-weight: 800;
          letter-spacing: 0;
        }
        .mercury-topnav .mnav-links {
          display: flex;
          align-items: center;
          gap: 4px;
        }
        .mercury-topnav a.mnav-link {
          position: relative;
          display: inline-flex;
          align-items: center;
          gap: 7px;
          padding: 8px 11px;
          border-radius: 8px;
          background: none;
          color: #a1a1aa;
          text-decoration: none;
          font-size: 12.5px;
          font-weight: 500;
          white-space: nowrap;
          transition: color 0.15s ease, background 0.15s ease;
        }
        .mercury-topnav a.mnav-link:hover {
          color: #fafafa;
          background: #ffffff0a;
        }
        .mercury-topnav a.mnav-link.mnav-active {
          color: #fafafa;
          background: #ffffff0d;
        }
        .mercury-topnav a.mnav-link.mnav-active::after {
          content: '';
          position: absolute;
          left: 11px;
          right: 11px;
          bottom: 2px;
          height: 2px;
          border-radius: 2px;
          background: #5bf3c6;
        }
        .mercury-topnav .mnav-right {
          display: flex;
          align-items: center;
          gap: 10px;
        }
        .mercury-topnav a.mnav-github {
          display: inline-flex;
          align-items: center;
          justify-content: center;
          width: 30px;
          height: 30px;
          padding: 0;
          border-radius: 8px;
          background: none;
          color: #a1a1aa;
          text-decoration: none;
          transition: color 0.15s ease, background 0.15s ease;
        }
        .mercury-topnav a.mnav-github:hover {
          color: #fafafa;
          background: #ffffff0a;
        }
        .mercury-topnav .mnav-fuji {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          padding: 5px 10px;
          border-radius: 20px;
          border: 1px solid #ffffff14;
          background: #16161b;
          color: #a1a1aa;
          font-size: 11px;
          letter-spacing: 0.3px;
          white-space: nowrap;
        }
        .mercury-topnav .mnav-dot {
          width: 6px;
          height: 6px;
          border-radius: 50%;
          background: #e84142;
          box-shadow: 0 0 6px #e84142aa;
        }
        @media (max-width: 720px) {
          .mercury-topnav .mnav-inner {
            gap: 10px;
            flex-wrap: wrap;
            padding: 8px 0;
          }
          .mercury-topnav .mnav-links {
            order: 3;
            width: 100%;
            overflow-x: auto;
          }
          .mercury-topnav .mnav-fuji {
            display: none;
          }
        }
      `}</style>
      <div className="mnav-inner">
        <Link href="/" className="mnav-brand">
          <span className="mnav-badge">M</span>
          MERCURY
        </Link>
        <div className="mnav-links">
          {links.map(({ href, label }) => (
            <Link
              key={href}
              href={href}
              className={'mnav-link' + (isActive(href) ? ' mnav-active' : '')}
              aria-current={isActive(href) ? 'page' : undefined}
            >
              {label}
            </Link>
          ))}
        </div>
        <div className="mnav-right">
          <a
            href="https://github.com/Samer-Gassouma/avaxcrew"
            className="mnav-github"
            target="_blank"
            rel="noreferrer"
            aria-label="GitHub repository"
          >
            <svg width="17" height="17" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d="M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.11.79-.25.79-.56v-2c-3.2.7-3.88-1.54-3.88-1.54-.52-1.33-1.28-1.69-1.28-1.69-1.05-.71.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.56-.29-5.25-1.28-5.25-5.7 0-1.26.45-2.29 1.19-3.1-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.18 1.18a11.05 11.05 0 0 1 5.79 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.84 1.19 3.1 0 4.43-2.7 5.4-5.27 5.69.41.36.78 1.06.78 2.14v3.17c0 .31.21.68.8.56A11.5 11.5 0 0 0 12 .5Z" />
            </svg>
          </a>
          <span className="mnav-fuji">
            <span className="mnav-dot" />
            Avalanche Fuji
          </span>
        </div>
      </div>
    </div>
  );
}
