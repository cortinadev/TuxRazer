// SPDX-License-Identifier: GPL-3.0-or-later
import { useId, useRef, useState, type SyntheticEvent } from "react";
import type { RemapProfile } from "../../bindings/RemapProfile";
import { LIMITS } from "../../lib/remap";
import { Dialog } from "../Dialog";

interface Props {
  profiles: readonly RemapProfile[];
  selectedId: string | null;
  activeId: string | null;
  disabled: boolean;
  onSelect: (id: string) => void;
  onNew: () => void;
  onRename: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
}

/** Profile selector with new / rename / duplicate / delete. */
export function ProfileBar({
  profiles,
  selectedId,
  activeId,
  disabled,
  onSelect,
  onNew,
  onRename,
  onDuplicate,
  onDelete,
}: Props) {
  const id = useId();
  const selected = profiles.find((p) => p.id === selectedId);
  return (
    <div className="profile-bar">
      {profiles.length > 0 && (
        <div className="field field-inline">
          <label htmlFor={`${id}-sel`}>Remap profile</label>
          <select
            id={`${id}-sel`}
            value={selectedId ?? ""}
            disabled={disabled}
            onChange={(e) => onSelect(e.target.value)}
          >
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
                {p.id === activeId ? " (active)" : ""}
              </option>
            ))}
          </select>
        </div>
      )}
      <div className="profile-bar-actions">
        <button
          type="button"
          className="btn btn-secondary btn-small"
          disabled={disabled}
          onClick={onNew}
        >
          New profile
        </button>
        {selected && (
          <>
            <button
              type="button"
              className="btn btn-ghost btn-small"
              disabled={disabled}
              aria-label={`Rename ${selected.name}`}
              onClick={onRename}
            >
              Rename
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-small"
              disabled={disabled}
              aria-label={`Duplicate ${selected.name}`}
              onClick={onDuplicate}
            >
              Duplicate
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-small btn-danger-text"
              disabled={disabled}
              aria-label={`Delete ${selected.name}`}
              onClick={onDelete}
            >
              Delete
            </button>
          </>
        )}
      </div>
    </div>
  );
}

/** Asks for a profile name (new or rename). */
export function NameDialog({
  title,
  initial,
  confirmLabel,
  onSubmit,
  onClose,
}: {
  title: string;
  initial: string;
  confirmLabel: string;
  onSubmit: (name: string) => void;
  onClose: () => void;
}) {
  const id = useId();
  const [name, setName] = useState(initial);
  const inputRef = useRef<HTMLInputElement>(null);
  const trimmed = name.trim();
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (trimmed) onSubmit(trimmed);
  };
  return (
    <Dialog
      title={title}
      onClose={onClose}
      initialFocus={inputRef}
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" form={`${id}-form`} className="btn btn-primary" disabled={!trimmed}>
            {confirmLabel}
          </button>
        </>
      }
    >
      <form id={`${id}-form`} onSubmit={submit} className="field">
        <label htmlFor={`${id}-name`}>Profile name</label>
        <input
          ref={inputRef}
          id={`${id}-name`}
          type="text"
          value={name}
          maxLength={LIMITS.nameMaxChars}
          required
          onChange={(e) => setName(e.target.value)}
        />
      </form>
    </Dialog>
  );
}
