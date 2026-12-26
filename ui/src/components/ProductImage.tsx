// SPDX-License-Identifier: GPL-3.0-or-later
// Opt-in product photos: the device header hero, the first-time prompt and
// the setting. Photos come from the vendor's servers through the backend
// (downloaded once, then cached); TuxRazer bundles none of them.
import { useId, useState } from "react";
import type { Device } from "../bindings/Device";
import type { ZoneState } from "../bindings/ZoneState";
import { photoCalibrationOf } from "../lib/mouseLayout";
import { useDeviceImage, useImagePrefs } from "../store/deviceImages";
import { DeviceArt, hasDeviceArt, type ZoneColors } from "./art/DeviceArt";

export const IMAGE_PROMPT_TEXT =
  "Show product images from Razer's servers? TuxRazer downloads each device's image once and keeps it on this computer.";

/** The header illustration: the product photo when available, else line-art. */
export function DeviceHero({ device, zoneColors }: { device: Device; zoneColors: ZoneColors }) {
  const { image } = useDeviceImage(device.id);
  if (image?.src) {
    return (
      <div className="device-hero device-hero-photo" data-kind={device.kind}>
        {/* Decorative: the device name is the page heading. */}
        <img className="device-photo" src={image.src} alt="" draggable={false} />
      </div>
    );
  }
  if (!hasDeviceArt(device.kind)) return null;
  return (
    <div className="device-hero">
      <DeviceArt kind={device.kind} zoneColors={zoneColors} />
    </div>
  );
}

/**
 * The Lighting tab illustration. With a product photo, each zone calibrated on
 * that photo (`PhotoCalibration.lights`) is tinted with its color: the
 * "color" blend recolors the photo's own lit parts and leaves the black body
 * black. A zone that is off is dimmed; one whose effect has no single color
 * (spectrum, wave…) keeps the photo's own lights. Without a photo, line-art.
 */
export function LightingArt({
  device,
  lighting,
  zoneColors,
}: {
  device: Device;
  lighting: readonly ZoneState[];
  zoneColors: ZoneColors;
}) {
  const { image } = useDeviceImage(device.id);
  const glowId = useId();
  if (!image?.src) {
    if (!hasDeviceArt(device.kind)) return null;
    return <DeviceArt kind={device.kind} zoneColors={zoneColors} />;
  }
  const cal = photoCalibrationOf(image.url);
  if (!cal) {
    return <img className="lighting-photo" src={image.src} alt="" draggable={false} />;
  }
  const { view } = cal;
  // Main first, so a zone drawn after it (the logo) wins where they overlap.
  const zones = lighting
    .filter((z) => cal.lights?.[z.zone])
    .sort((a, b) => Number(b.zone === "main") - Number(a.zone === "main"));
  return (
    <svg
      className="lighting-photo device-art"
      viewBox={`${view.x} ${view.y} ${view.width} ${view.height}`}
      aria-hidden="true"
    >
      <defs>
        <filter id={glowId} x="-20%" y="-20%" width="140%" height="140%">
          <feGaussianBlur stdDeviation="5" />
        </filter>
      </defs>
      <image href={image.src} width={cal.width} height={cal.height} />
      {zones.map((z) => {
        const light = cal.lights?.[z.zone];
        if (!light) return null;
        const off = z.brightness === 0 || z.effect?.kind === "none";
        const color = off ? undefined : zoneColors[z.zone];
        if (!off && !color) return null;
        const paint = off ? "#0c0e0f" : (color as string);
        const shape = {
          d: light.d,
          fill: light.stroke ? "none" : paint,
          stroke: light.stroke ? paint : "none",
          strokeWidth: light.stroke,
          strokeLinecap: "round" as const,
          filter: `url(#${CSS.escape(glowId)})`,
        };
        return (
          <g key={z.zone} className={`lighting-photo-zone zone-${z.zone}`} data-zone={z.zone}>
            {off ? (
              <path {...shape} opacity={0.85} />
            ) : (
              <>
                <path {...shape} style={{ mixBlendMode: "color" }} />
                <path {...shape} opacity={0.35} style={{ mixBlendMode: "screen" }} />
              </>
            )}
          </g>
        );
      })}
    </svg>
  );
}

/**
 * Asked once, on the first device page that could show a photo. Hidden for
 * good after Show or Not now; the choice can be changed in Diagnostics.
 */
export function ImagePrompt({ deviceId }: { deviceId: string }) {
  const { image, prefs, store } = useDeviceImage(deviceId);
  const [busy, setBusy] = useState(false);
  if (!image || !prefs || prefs.asked) return null;
  const choose = (enabled: boolean) => {
    setBusy(true);
    store
      .setEnabled(enabled)
      .catch((err: unknown) => console.warn("Cannot save the image preference", err))
      .finally(() => setBusy(false));
  };
  return (
    <aside className="image-prompt" aria-label="Product images">
      <p>{IMAGE_PROMPT_TEXT}</p>
      <div className="image-prompt-actions">
        <button
          type="button"
          className="btn btn-primary btn-small"
          disabled={busy}
          onClick={() => choose(true)}
        >
          Show
        </button>
        <button
          type="button"
          className="btn btn-ghost btn-small"
          disabled={busy}
          onClick={() => choose(false)}
        >
          Not now
        </button>
      </div>
    </aside>
  );
}

/** The setting: a switch with what it does and where images come from. */
export function ImagePrefsSetting() {
  const id = useId();
  const { prefs, store } = useImagePrefs();
  const [error, setError] = useState<string | null>(null);
  const toggle = (enabled: boolean) => {
    setError(null);
    store.setEnabled(enabled).catch(() => setError("The setting could not be saved."));
  };
  return (
    <section className="settings-section" aria-labelledby={`${id}-h`}>
      <h2 id={`${id}-h`} className="h3">
        Product images
      </h2>
      <label className="checkbox">
        <input
          type="checkbox"
          className="switch"
          checked={prefs?.enabled ?? false}
          disabled={!prefs}
          aria-describedby={`${id}-d`}
          onChange={(e) => toggle(e.target.checked)}
        />
        Show product images from Razer&apos;s servers
      </label>
      <p id={`${id}-d`} className="muted small">
        Off by default. When on, TuxRazer downloads each device&apos;s official image once, from the
        address the OpenRazer daemon reports (dl.razerzone.com or assets.razerzone.com), and keeps
        it on this computer. The download reveals your IP address to Razer. Nothing else is sent.
      </p>
      {error && (
        <p className="field-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
