"use client";

import { useCallback, useState, useSyncExternalStore } from "react";
import type { MouseEvent, ChangeEvent } from "react";

import { gqlRequest } from "@/lib/gql-request";
import {
  dispatchOutbox,
  getOutboxState,
  getServerOutboxState,
  subscribeOutbox,
} from "@/lib/outbox-store";

interface Child {
  id: string;
  name: string;
}

function UnassignedEntries({ active }: { active: Child[] }) {
  const { outbox } = useSyncExternalStore(
    subscribeOutbox,
    getOutboxState,
    getServerOutboxState
  );
  const entries = Object.values(outbox).filter(
    (entry) => entry.op === "create" && !entry.event.babyId
  );
  const [message, setMessage] = useState("");
  const assign = useCallback(
    async (event: MouseEvent<HTMLButtonElement>) => {
      const { value, dataset } = event.currentTarget;
      const id = dataset.entry;
      const child = active.find((item) => item.id === value);
      if (!id || !child) return;
      try {
        const current = await gqlRequest<{ myBabies: Child[] }>(
          "query { myBabies { id name } }"
        );
        if (
          !current.myBabies.some(
            (item) => item.id === value && item.name === child.name
          )
        ) {
          setMessage(
            "This child is no longer available. The entry is still on this device."
          );
          return;
        }
        dispatchOutbox({ type: "assign", id, babyId: value });
        setMessage("");
      } catch {
        setMessage("Reconnect to check the child before saving.");
      }
    },
    [active]
  );
  if (!entries.length || !active.length) return null;
  return (
    <section className="space-y-3">
      <h3 className="font-semibold">Offline entries without a child</h3>
      {message && <p role="alert">{message}</p>}
      {entries.map(({ event }) => (
        <div key={event.id}>
          <p>
            {event.type} · {new Date(event.startedAt).toLocaleString()}
          </p>
          {active.map((child) => (
            <button
              type="button"
              key={child.id}
              className="block min-h-11 font-semibold text-primary-700"
              data-entry={event.id}
              value={child.id}
              onClick={assign}
            >
              Save for {child.name}
            </button>
          ))}
        </div>
      ))}
    </section>
  );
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
          <UnassignedEntries active={active} />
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
