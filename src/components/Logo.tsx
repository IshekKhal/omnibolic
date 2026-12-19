import React, { useId } from "react";

export const OmnibolicLogo: React.FC<{ className?: string; size?: number }> = ({
  className = "",
  size = 28,
}) => {
  const uid = useId().replace(/:/g, "");
  const bgId = `omni-bg-${uid}`;
  const rimId = `omni-rim-${uid}`;
  const ringId = `omni-ring-${uid}`;
  const arrowId = `omni-arrow-${uid}`;
  const barId = `omni-bar-${uid}`;

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 1024 1024"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
    >
      <defs>
        <linearGradient id={bgId} x1="512" y1="60" x2="512" y2="964" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#162033" />
          <stop offset="55%" stopColor="#0B1120" />
          <stop offset="100%" stopColor="#050811" />
        </linearGradient>
        <linearGradient id={rimId} x1="512" y1="60" x2="512" y2="964" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.24" />
          <stop offset="40%" stopColor="#38BDF8" stopOpacity="0.18" />
          <stop offset="100%" stopColor="#0F172A" stopOpacity="0.5" />
        </linearGradient>
        <linearGradient id={ringId} x1="220" y1="220" x2="804" y2="804" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#38BDF8" />
          <stop offset="55%" stopColor="#0EA5E9" />
          <stop offset="100%" stopColor="#2563EB" />
        </linearGradient>
        <linearGradient id={arrowId} x1="512" y1="260" x2="512" y2="660" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#FFFFFF" />
          <stop offset="100%" stopColor="#BAE6FD" />
        </linearGradient>
        <linearGradient id={barId} x1="340" y1="700" x2="684" y2="700" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#38BDF8" />
          <stop offset="50%" stopColor="#60A5FA" />
          <stop offset="100%" stopColor="#2563EB" />
        </linearGradient>
      </defs>

      <rect x="44" y="44" width="936" height="936" rx="216" fill={`url(#${bgId})`} />
      <rect x="48" y="48" width="928" height="928" rx="212" stroke={`url(#${rimId})`} strokeWidth="10" />

      <path
        d="M306 306C359.3 252.7 432.8 220 512 220C673.3 220 804 350.7 804 512C804 617.1 748.5 709.3 665.1 760.8"
        stroke={`url(#${ringId})`}
        strokeWidth="52"
        strokeLinecap="round"
      />
      <path
        d="M718 718C664.7 771.3 591.2 804 512 804C350.7 804 220 673.3 220 512C220 406.9 275.5 314.7 358.9 263.2"
        stroke={`url(#${ringId})`}
        strokeWidth="52"
        strokeLinecap="round"
        strokeOpacity="0.42"
      />

      <path
        d="M512 296V604"
        stroke={`url(#${arrowId})`}
        strokeWidth="58"
        strokeLinecap="round"
      />
      <path
        d="M376 492L512 628L648 492"
        stroke={`url(#${arrowId})`}
        strokeWidth="58"
        strokeLinecap="round"
        strokeLinejoin="round"
      />

      <rect x="358" y="688" width="308" height="48" rx="24" fill={`url(#${barId})`} />
    </svg>
  );
};
