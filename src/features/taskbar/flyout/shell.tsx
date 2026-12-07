import type { CSSProperties, ReactNode } from "react";
import "./flyout.css";

export function FlyoutCard({
  children,
  className = "",
  style,
}: {
  children: ReactNode;
  className?: string;
  style?: CSSProperties;
}) {
  return (
    <div className={`flyout-card ${className}`.trim()} style={style}>
      {children}
    </div>
  );
}

export function FlyoutFooter({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  return <div className={`flyout-footer ${className}`.trim()}>{children}</div>;
}

export function FlyoutFooterLink({
  label,
  onClick,
}: {
  label: string;
  onClick: () => void;
}) {
  return (
    <button type="button" className="flyout-footer-link" onClick={onClick}>
      {label}
    </button>
  );
}

export function WinKeyGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" aria-hidden="true">
      <rect x="0.5" y="0.5" width="6.5" height="6.5" rx="0.5" fill="currentColor" />
      <rect x="9" y="0.5" width="6.5" height="6.5" rx="0.5" fill="currentColor" />
      <rect x="0.5" y="9" width="6.5" height="6.5" rx="0.5" fill="currentColor" />
      <rect x="9" y="9" width="6.5" height="6.5" rx="0.5" fill="currentColor" />
    </svg>
  );
}
