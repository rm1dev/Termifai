// Conventional "AI sparkles" icon; color comes from currentColor, CSS twinkle on hover.
export function HomaiIcon({ className }: { className?: string }) {
  return <svg className={`homai-animated-icon ${className ?? ""}`} width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <path className="homai-star homai-star-main" d="M10 3c.7 4.2 3.3 6.8 7.5 7.5C13.3 11.2 10.7 13.8 10 18c-.7-4.2-3.3-6.8-7.5-7.5C6.7 9.8 9.3 7.2 10 3z" />
    <path className="homai-star homai-star-a" d="M19 2c.3 1.6 1.4 2.7 3 3-1.6.3-2.7 1.4-3 3-.3-1.6-1.4-2.7-3-3 1.6-.3 2.7-1.4 3-3z" />
    <path className="homai-star homai-star-b" d="M18 15c.3 1.6 1.4 2.7 3 3-1.6.3-2.7 1.4-3 3-.3-1.6-1.4-2.7-3-3 1.6-.3 2.7-1.4 3-3z" />
  </svg>;
}
