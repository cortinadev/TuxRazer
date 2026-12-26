// SPDX-License-Identifier: GPL-3.0-or-later
import { useRef, type KeyboardEvent, type ReactNode } from "react";

export interface TabItem<T extends string> {
  id: T;
  label: string;
  icon?: ReactNode;
}

interface Props<T extends string> {
  /** Accessible name of the tab list. */
  label: string;
  /** Prefix for the tab and panel element ids (see `tabIds`). */
  idBase: string;
  items: readonly TabItem<T>[];
  value: T;
  onChange: (id: T) => void;
}

/** Element ids shared by a tab and its panel. */
export function tabIds(idBase: string, id: string) {
  return { tab: `${idBase}-tab-${id}`, panel: `${idBase}-panel-${id}` };
}

/**
 * WAI-ARIA tab list with automatic activation: Left/Right (and Home/End) move
 * focus and select; only the selected tab is in the Tab order. Panels are
 * rendered by the caller with `TabPanel`.
 */
export function Tabs<T extends string>({ label, idBase, items, value, onChange }: Props<T>) {
  const refs = useRef(new Map<T, HTMLButtonElement>());

  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>) => {
    const i = items.findIndex((t) => t.id === value);
    let next: number;
    if (e.key === "ArrowRight") next = (i + 1) % items.length;
    else if (e.key === "ArrowLeft") next = (i - 1 + items.length) % items.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    else return;
    e.preventDefault();
    const id = items[next]?.id;
    if (id === undefined) return;
    onChange(id);
    refs.current.get(id)?.focus();
  };

  return (
    <div className="tabs" role="tablist" aria-label={label}>
      {items.map((t) => {
        const ids = tabIds(idBase, t.id);
        const selected = t.id === value;
        return (
          <button
            key={t.id}
            ref={(el) => {
              if (el) refs.current.set(t.id, el);
              else refs.current.delete(t.id);
            }}
            type="button"
            role="tab"
            id={ids.tab}
            className="tab"
            aria-selected={selected}
            aria-controls={ids.panel}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(t.id)}
            onKeyDown={onKeyDown}
          >
            {t.icon}
            <span>{t.label}</span>
          </button>
        );
      })}
    </div>
  );
}

/**
 * Panel for one tab. Inactive panels stay mounted (hidden) so unsaved drafts
 * and in-flight loads survive switching tabs.
 */
export function TabPanel({
  idBase,
  id,
  active,
  labelled = true,
  className,
  children,
}: {
  idBase: string;
  id: string;
  active: boolean;
  /** False when the panel's tab is not rendered (nothing to label it). */
  labelled?: boolean;
  className?: string;
  children: ReactNode;
}) {
  const ids = tabIds(idBase, id);
  return (
    <div
      role={labelled ? "tabpanel" : undefined}
      id={ids.panel}
      aria-labelledby={labelled ? ids.tab : undefined}
      hidden={!active}
      className={className ? `tab-panel ${className}` : "tab-panel"}
    >
      {children}
    </div>
  );
}
