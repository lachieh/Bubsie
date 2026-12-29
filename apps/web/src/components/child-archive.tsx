"use client";

import { useCallback, useState } from "react";
import type { MouseEvent, ChangeEvent } from "react";

import { gqlRequest } from "@/lib/gql-request";

interface Child {
  id: string;
  name: string;
}

export function ChildArchive({
  active,
  removed,
}: {
  active: Child[];
  removed: Child[];
}) {
  const [confirm, setConfirm] = useState<Child | null>(null);
  const [typed, setTyped] = useState<string | null>(null);
  const matched = Boolean(
    typed?.trim() && typed.trim() === confirm?.name.trim()
  );
  const next = useCallback(() => setTyped(""), []);
  const typeName = useCallback(
    (event: ChangeEvent<HTMLInputElement>) =>
      setTyped(event.currentTarget.value),
    []
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const change = useCallback(
    async (child: Child, archived: boolean, confirmedName?: string) => {
      if (busy) return;
      setBusy(true);
      setError("");
      try {
        const result = await gqlRequest<{ setBabyArchived: boolean }>(
          `mutation($id:String!,$name:String!,$archived:Boolean!,$confirmedName:String){setBabyArchived(id:$id,name:$name,archived:$archived,confirmedName:$confirmedName)}`,
          { id: child.id, name: child.name, archived, confirmedName }
        );
        if (!result?.setBabyArchived) throw new Error("No confirmation");
        window.location.replace("/dashboard");
      } catch {
        setError(
          "Could not confirm this change. Check your connection and refresh."
        );
        setBusy(false);
      }
    },
    [busy]
  );
  const cancel = useCallback(() => {
    setConfirm(null);
    setTyped(null);
    setError("");
  }, []);
  const remove = useCallback(() => {
    if (confirm && matched && typed) void change(confirm, true, typed);
  }, [confirm, change, matched, typed]);
  const choose = useCallback(
    (event: MouseEvent<HTMLButtonElement>) => {
      const id = event.currentTarget.value;
      const child = active.find((item) => item.id === id);
      if (child) {
        setTyped(null);
        setConfirm(child);
        return;
      }
      const archived = removed.find((item) => item.id === id);
      if (archived) void change(archived, false);
    },
    [active, removed, change]
  );
  if (!(active.length || removed.length)) return null;
  return (
    <section className="space-y-3 px-5 py-4 text-left">
      {confirm ? (
        <div
          role="alertdialog"
          aria-label={`Remove ${confirm.name}?`}
          className="space-y-3"
        >
          <h3 className="font-semibold">Remove {confirm.name}?</h3>
          {typed === null ? (
            <p>
              This stops running timers and removes {confirm.name} for everyone
              in your family. History and measurements are saved. You can
              restore {confirm.name} later.
            </p>
          ) : (
            <label className="block">
              Enter {confirm.name.trim()} to remove
              <input
                className="mt-2 block w-full rounded-lg border p-3"
                autoComplete="off"
                autoCapitalize="none"
                spellCheck={false}
                value={typed}
                onChange={typeName}
                disabled={busy}
              />
            </label>
          )}
          <div className="flex justify-between">
            <button
              type="button"
              disabled={busy}
              className="min-h-11"
              onClick={cancel}
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={busy || (typed !== null && !matched)}
              className="min-h-11 font-semibold text-red-700 disabled:opacity-40"
              onClick={typed === null ? next : remove}
            >
              {typed === null ? "Continue" : `Remove ${confirm.name}`}
            </button>
          </div>
        </div>
      ) : (
        <>
          {active.map((child) => (
            <button
              type="button"
              className="block min-h-11 text-red-700"
              disabled={busy}
              key={child.id}
              onClick={choose}
              value={child.id}
            >
              Remove {child.name}
            </button>
          ))}
          {removed.length > 0 && (
            <h3 className="font-semibold">Removed children</h3>
          )}
          {removed.map((child) => (
            <button
              type="button"
              className="block min-h-11 font-semibold text-primary-700"
              disabled={busy}
              key={child.id}
              onClick={choose}
              value={child.id}
            >
              Restore {child.name}
            </button>
          ))}
        </>
      )}
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
