"use client";

import type { ChangeEvent, FormEvent } from "react";
import { useCallback, useRef, useState } from "react";

import {
  loginServerOrigin,
  saveLoginServer,
} from "../../../../public/rune/account-storage.js";

const textButton =
  "mx-auto flex min-h-11 w-fit items-center text-sm font-semibold text-primary-ink disabled:text-neutral-400";

export function ServerSettings({
  busy,
  draft,
  onDraft,
  onSaved,
  server,
}: {
  busy: boolean;
  draft: string | null;
  onDraft: (address: string | null) => void;
  onSaved: (server: string | null) => void;
  server: string | null;
}) {
  const [error, setError] = useState("");
  const trigger = useRef<HTMLButtonElement>(null);
  const toggle = useCallback(() => {
    setError("");
    onDraft(draft === null ? (server ?? location.origin) : null);
  }, [draft, onDraft, server]);
  const change = useCallback(
    (event: ChangeEvent<HTMLInputElement>) => {
      setError("");
      onDraft(event.target.value);
    },
    [onDraft]
  );
  const save = useCallback(
    (address: string) => {
      const origin = loginServerOrigin(address);
      if (!origin) {
        setError(
          "Enter a server URL like https://family.example.com without a password or sign-in code."
        );
        return;
      }
      try {
        saveLoginServer(origin);
      } catch {
        setError("Allow site storage to remember your server and try again.");
        return;
      }
      onSaved(origin === location.origin ? null : origin);
      onDraft(null);
      setError("");
      trigger.current?.focus();
    },
    [onDraft, onSaved]
  );
  const submit = useCallback(
    (event: FormEvent<HTMLFormElement>) => {
      event.preventDefault();
      if (draft !== null) save(draft);
    },
    [draft, save]
  );
  const reset = useCallback(() => save(location.origin), [save]);

  return (
    <>
      <button
        aria-controls="server-settings"
        aria-expanded={draft !== null}
        className={textButton}
        disabled={busy}
        onClick={toggle}
        ref={trigger}
        type="button"
      >
        Advanced
      </button>
      <div id="server-settings">
        {draft !== null && (
          <form className="my-3 flex flex-col gap-3" onSubmit={submit}>
            <label
              className="text-sm font-semibold text-neutral-800"
              htmlFor="server-url"
            >
              Server URL
            </label>
            <input
              aria-describedby="server-help"
              aria-invalid={!!error}
              autoCapitalize="none"
              autoComplete="off"
              autoCorrect="off"
              className="min-h-12 w-full rounded-xl border border-neutral-200 bg-surface-raised px-4 py-3 text-base text-neutral-800"
              id="server-url"
              inputMode="url"
              onChange={change}
              placeholder="https://family.example.com"
              required
              spellCheck={false}
              type="text"
              value={draft}
            />
            <p
              className="text-sm leading-relaxed text-neutral-600"
              id="server-help"
            >
              Use the web address of a Bubsie server you trust. This browser
              remembers it when you’re signed out.
            </p>
            {error && (
              <p className="text-sm text-danger-600" role="alert">
                {error}
              </p>
            )}
            <button
              className="min-h-12 rounded-xl border border-neutral-200 bg-surface-raised font-semibold text-neutral-800"
              type="submit"
            >
              Save server
            </button>
            {server && (
              <button className={textButton} onClick={reset} type="button">
                Use default
              </button>
            )}
          </form>
        )}
      </div>
    </>
  );
}
