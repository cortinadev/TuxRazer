// SPDX-License-Identifier: GPL-3.0-or-later
// TuxRazer's own mark: a penguin wearing a headset, on a dark rounded tile.
// The same artwork is the app icon (src-tauri/icons/icon.svg) and the
// favicon. Original artwork; it is not derived from any vendor logo.

export function BrandMark({ size = 30 }: { size?: number }) {
  return (
    <svg
      className="brand-mark"
      width={size}
      height={size}
      viewBox="0 0 512 512"
      aria-hidden="true"
      focusable="false"
    >
      <rect
        x="22"
        y="22"
        width="468"
        height="468"
        rx="120"
        fill="#101415"
        stroke="#44D62C"
        strokeWidth="7"
      />
      <path
        d="M137 268 V211 C137 141 189 101 256 101 S375 141 375 211 V268"
        fill="none"
        stroke="#44D62C"
        strokeWidth="22"
        strokeLinecap="round"
      />
      <path
        d="M137 203 C116 203 105 217 105 235 V252 C105 272 119 286 137 286 Q144 286 144 277 V212 Q144 203 137 203Z M375 203 C396 203 407 217 407 235 V252 C407 272 393 286 375 286 Q368 286 368 277 V212 Q368 203 375 203Z"
        fill="#44D62C"
      />
      <path
        d="M96 428 C96 367 160 341 160 279 V253 C160 191 201 149 256 149 C311 149 352 191 352 253 V279 C352 341 416 367 416 428"
        fill="none"
        stroke="#F5F5F5"
        strokeWidth="13"
        strokeLinecap="round"
      />
      <ellipse cx="204" cy="236" rx="11" ry="17" fill="#F5F5F5" />
      <ellipse cx="308" cy="236" rx="11" ry="17" fill="#F5F5F5" />
      <path d="M213 267 Q256 238 299 267 Q270 296 256 296 Q242 296 213 267Z" fill="#44D62C" />
      <path
        d="M149 438 C155 382 215 313 256 313 C297 313 357 382 363 438 Q256 450 149 438Z"
        fill="#F5F5F5"
      />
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
