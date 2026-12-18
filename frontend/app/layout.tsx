import './style.css';
import TopNav from '../src/components/TopNav';
export const metadata = { title: 'MERCURY • Mission Control' };
export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body>
        <TopNav />
        {children}
      </body>
    </html>
  );
}
