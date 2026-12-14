import type { WeatherIconKind } from "./model";

export function WeatherIcon({
  kind,
  className = "h-5 w-5",
}: {
  kind: WeatherIconKind;
  className?: string;
}) {
  switch (kind) {
    case "clear-day":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <circle
            cx="12"
            cy="12"
            r="4.5"
            fill="var(--color-signal-5, #ff9f0a)"
            stroke="var(--color-signal-5, #ff9f0a)"
            strokeWidth="1.5"
          />
          <path
            d="M12 2.5v2.2M12 19.3v2.2M4.9 4.9l1.6 1.6M17.5 17.5l1.6 1.6M2.5 12h2.2M19.3 12h2.2M4.9 19.1l1.6-1.6M17.5 6.5l1.6-1.6"
            stroke="var(--color-signal-5, #ff9f0a)"
            strokeWidth="1.7"
            strokeLinecap="round"
          />
        </svg>
      );
    case "clear-night":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M15.2 4.2a7.8 7.8 0 1 0 4.6 13.7 6.5 6.5 0 0 1-4.6-13.7z"
            fill="var(--color-signal-4, #5e5ce6)"
            fillOpacity="0.28"
            stroke="var(--color-signal-4, #5e5ce6)"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "partly-cloudy-day":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <circle cx="9.2" cy="8.5" r="3.2" fill="var(--color-signal-5, #ff9f0a)" />
          <path
            d="M9.2 3.2v1.3M4.4 5l1 1M3.2 8.5h1.3M14 5l-1 1"
            stroke="var(--color-signal-5, #ff9f0a)"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
          <path
            d="M8.5 19h8.6a3.4 3.4 0 0 0 .4-6.77A4.7 4.7 0 0 0 8.4 11.4a3.3 3.3 0 0 0 .1 7.6z"
            fill="currentColor"
            fillOpacity="0.16"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "partly-cloudy-night":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M10.4 4.2a4.6 4.6 0 1 0 3.4 7.7 3.9 3.9 0 0 1-3.4-7.7z"
            fill="var(--color-signal-4, #5e5ce6)"
            fillOpacity="0.3"
            stroke="var(--color-signal-4, #5e5ce6)"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path
            d="M8.5 19h8.6a3.4 3.4 0 0 0 .4-6.77A4.7 4.7 0 0 0 8.4 11.4a3.3 3.3 0 0 0 .1 7.6z"
            fill="currentColor"
            fillOpacity="0.16"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "cloudy":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M7.2 18.5h10.2a3.8 3.8 0 0 0 .4-7.58A5.4 5.4 0 0 0 7.1 9.8a3.8 3.8 0 0 0 .1 8.7z"
            fill="currentColor"
            fillOpacity="0.16"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "fog":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M7 13.5h10.2a3.3 3.3 0 0 0 .3-6.58A4.7 4.7 0 0 0 7.1 6.2a3.3 3.3 0 0 0-.1 7.3z"
            fill="currentColor"
            fillOpacity="0.14"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path
            d="M4.5 16.5h15M6.5 19.5h11"
            stroke="currentColor"
            strokeOpacity="0.7"
            strokeWidth="1.6"
            strokeLinecap="round"
          />
        </svg>
      );
    case "drizzle":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M7.2 15.2h10a3.4 3.4 0 0 0 .3-6.78A4.8 4.8 0 0 0 7.2 7.6a3.4 3.4 0 0 0 0 7.6z"
            fill="currentColor"
            fillOpacity="0.14"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path
            d="M8.5 18l-.8 2M12.5 18l-.8 2M16.5 18l-.8 2"
            stroke="var(--color-signal-2, #64d2ff)"
            strokeWidth="1.7"
            strokeLinecap="round"
          />
        </svg>
      );
    case "rain":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M7.2 14.8h10a3.4 3.4 0 0 0 .3-6.78A4.8 4.8 0 0 0 7.2 7.2a3.4 3.4 0 0 0 0 7.6z"
            fill="currentColor"
            fillOpacity="0.15"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path
            d="M8.5 17.3l-1.2 3.2M12.5 17.3l-1.2 3.2M16.5 17.3l-1.2 3.2"
            stroke="var(--color-signal-2, #64d2ff)"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
      );
    case "snow":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M7.2 14.8h10a3.4 3.4 0 0 0 .3-6.78A4.8 4.8 0 0 0 7.2 7.2a3.4 3.4 0 0 0 0 7.6z"
            fill="currentColor"
            fillOpacity="0.15"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <circle cx="8.5" cy="18.6" r="1.1" fill="var(--color-signal-2, #64d2ff)" />
          <circle cx="12.2" cy="20" r="1.1" fill="var(--color-signal-2, #64d2ff)" />
          <circle cx="15.8" cy="18.6" r="1.1" fill="var(--color-signal-2, #64d2ff)" />
        </svg>
      );
    case "storm":
      return (
        <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
          <path
            d="M7.2 14.4h10a3.4 3.4 0 0 0 .3-6.78A4.8 4.8 0 0 0 7.2 6.8a3.4 3.4 0 0 0 0 7.6z"
            fill="currentColor"
            fillOpacity="0.16"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path
            d="M12.7 14.4l-2.1 3.4h2.2l-1.4 3.4 3.9-4.7h-2.3l1.3-2.1z"
            fill="var(--color-mid, #ff9f0a)"
          />
        </svg>
      );
  }
}
