// SPDX-License-Identifier: GPL-3.0-or-later
// TuxRazer's own mark: a small line-drawn penguin. Original artwork; it is not
// derived from, and must not resemble, any vendor logo.

export function BrandMark({ size = 26 }: { size?: number }) {
  return (
    <svg
      className="brand-mark"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="M12 2.5c-3.6 0-6 3-6 7.2v4.3c0 4.1 2.7 7.5 6 7.5s6-3.4 6-7.5V9.7c0-4.2-2.4-7.2-6-7.2z" />
      <path d="M12 10.2c-1.9 0-3 1.7-3 4.1 0 2.6 1.3 4.6 3 4.6s3-2 3-4.6c0-2.4-1.1-4.1-3-4.1z" />
      <path d="M10.4 6.9h.01M13.6 6.9h.01" strokeWidth={2.2} />
      <path d="M11 8.4 12 9.3l1-.9" />
      <path d="M9.2 21.6h1.8M13 21.6h1.8" />
      <path d="M6 12.2 3.8 15.6M18 12.2l2.2 3.4" />
    </svg>
  );
}

export function Brand() {
  return (
    <div className="brand">
      <BrandMark />
      <span className="brand-name">TuxRazer</span>
    </div>
  );
}
