"use client";

import { useCallback, useState } from "react";
import type { MouseEvent } from "react";

import { useBabyContext } from "@/lib/baby-context";
import { gqlRequest } from "@/lib/gql-request";
import {
  dispatchOutbox,
  getOutboxState,
  currentUserOwnsOutbox,
} from "@/lib/outbox-store";
import { isDeviceMode } from "@/lib/use-device-mode";

interface Child {
  id: string;
  name: string;
}

const canAssign = (userId: string) =>
  currentUserOwnsOutbox(userId) && !isDeviceMode();

export function UnassignedEntries({
  active,
  userId,
}: {
  active: Child[];
  userId: string;
}) {
  const { unassignedEntries } = useBabyContext();
  const [checking, setChecking] = useState(false);
  const [message, setMessage] = useState("");
  const assign = useCallback(
    async (event: MouseEvent<HTMLButtonElement>) => {
      const { value, dataset } = event.currentTarget;
      const id = dataset.entry;
      const child = active.find((item) => item.id === value);
      if (!id || !child || checking || !canAssign(userId)) return;
      setChecking(true);
      setMessage("");
      try {
        const current = await gqlRequest<{
          me: { id: string } | null;
          myBabies: Child[];
        }>("query { me { id } myBabies { id name } }");
        if (current.me?.id !== userId || !canAssign(userId)) return;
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
        if (!getOutboxState().outbox[id]?.event.babyId) {
          setMessage("Refresh the list of children and try again.");
        }
      } catch {
        setMessage("Reconnect to check the child before saving.");
      } finally {
        setChecking(false);
      }
    },
    [active, checking, userId]
  );
  if (!unassignedEntries.length || !active.length || !canAssign(userId))
    return null;
  return (
    <section className="space-y-3">
      <h3 className="text-xs font-medium uppercase tracking-wider text-neutral-400">
        Offline entries without a child
      </h3>
      {message && <p role="alert">{message}</p>}
      {unassignedEntries.map((event) => (
        <div
          className="rounded-xl bg-neutral-50 px-4 py-3 text-sm"
          key={event.id}
        >
          <p>
            {event.type} · {new Date(event.startedAt).toLocaleString()}
          </p>
          {active.map((child) => (
            <button
              type="button"
              key={child.id}
              className="block min-h-11 font-semibold text-primary-ink disabled:opacity-50"
              data-entry={event.id}
              disabled={checking}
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
