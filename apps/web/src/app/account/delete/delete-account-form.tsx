"use client";

import Link from "next/link";
import type { ChangeEvent, FormEvent } from "react";
import { useCallback, useEffect, useRef, useState } from "react";

import { clearMemory } from "@/lib/app-cache";
import {
  currentUserEmail,
  currentUserId,
  gqlRequest,
  RequestRefusedError,
} from "@/lib/gql-request";
import { forgetOutbox } from "@/lib/outbox-store";

import { clearDeletedAccount } from "../../../../public/rune/account-storage.js";

const REQUEST = `mutation RequestAccountDeletion($email: String!) {
  requestAccountDeletion(email: $email)
}`;
const DELETE = `mutation DeleteAccount($email: String!, $code: String!, $confirmed: Boolean!) {
  deleteAccount(email: $email, code: $code, confirmed: $confirmed)
}`;
const CODE = /^\d{8}$/u;
const inputClass =
  "mt-2 min-h-12 w-full rounded-xl border border-neutral-300 bg-surface-raised px-4 text-base text-neutral-900";
const buttonClass =
  "min-h-12 rounded-xl px-5 py-3 font-semibold text-white disabled:opacity-50";
const resendDelay = 60;

const finishDeletion = (id: string) => {
  try {
    if (currentUserId() === id) {
      forgetOutbox();
      clearMemory();
    }
    clearDeletedAccount(id);
    return true;
  } catch {
    // The server already committed the deletion even if local storage is blocked.
    return false;
  }
};

const Consequences = () => (
  <div className="space-y-4 leading-7">
    <p>
      Use your Bubsie email address to get a confirmation code. You can do this
      without the app. Requesting a code leaves your account active.
    </p>
    <ul className="list-disc space-y-2 pl-5 marker:text-primary-ink">
      <li>
        Confirmation permanently deletes your account, passkeys and the entries
        and measurements you created, including their notes. All your devices
        lose server access. Unsent changes will be lost.
      </li>
      <li>
        Other caregivers keep the baby profiles and the records they created,
        including any edits or notes you added to their records. The family gets
        a new invitation code.
      </li>
      <li>
        If you’re the last caregiver, Bubsie also deletes your family, baby
        profiles and all remaining records.
      </li>
    </ul>
    <p className="font-semibold text-neutral-900">This cannot be undone.</p>
  </div>
);

export function DeleteAccountForm() {
  const [email, setEmail] = useState("");
  const [signedIn, setSignedIn] = useState(false);
  const [code, setCode] = useState("");
  const [confirmed, setConfirmed] = useState(false);
  const [sent, setSent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [cooldown, setCooldown] = useState(0);
  const [errorMessage, setError] = useState("");
  const [done, setDone] = useState<"clean" | "clearStorage" | null>(null);
  const codeField = useRef<HTMLInputElement>(null);
  const result = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    const address = currentUserEmail();
    if (address) {
      setEmail(address);
      setSignedIn(true);
    }
  }, []);
  useEffect(() => {
    if (cooldown <= 0) return;
    const timer = setTimeout(() => setCooldown((seconds) => seconds - 1), 1000);
    return () => clearTimeout(timer);
  }, [cooldown]);
  useEffect(() => {
    if (sent) codeField.current?.focus();
    if (done) result.current?.focus();
  }, [sent, done]);

  const changeEmail = useCallback(
    (event: ChangeEvent<HTMLInputElement>) => setEmail(event.target.value),
    []
  );
  const changeCode = useCallback((event: ChangeEvent<HTMLInputElement>) => {
    setCode(event.target.value);
    setConfirmed(false);
    setError("");
  }, []);
  const changeConfirmation = useCallback(
    (event: ChangeEvent<HTMLInputElement>) =>
      setConfirmed(event.target.checked),
    []
  );
  const startOver = useCallback(() => {
    setError("");
    setCooldown(0);
    setCode("");
    setConfirmed(false);
    setSent(false);
  }, []);

  const request = useCallback(async () => {
    if (busy || cooldown > 0) return;
    setBusy(true);
    setError("");
    try {
      const data = await gqlRequest<{ requestAccountDeletion: boolean }>(
        REQUEST,
        { email: email.trim() }
      );
      if (!data?.requestAccountDeletion) throw new Error("Code request failed");
      setCode("");
      setConfirmed(false);
      setCooldown(resendDelay);
      setSent(true);
    } catch (error) {
      setError(
        error instanceof RequestRefusedError
          ? error.message
          : "Couldn’t request a code. Check your connection and try again."
      );
    } finally {
      setBusy(false);
    }
  }, [busy, cooldown, email]);

  const submit = useCallback(
    async (event: FormEvent<HTMLFormElement>) => {
      event.preventDefault();
      if (busy || done) return;
      if (!sent) {
        await request();
        return;
      }
      if (!confirmed || !CODE.test(code)) return;
      setError("");
      setBusy(true);
      try {
        const data = await gqlRequest<{ deleteAccount: string }>(DELETE, {
          email: email.trim(),
          code,
          confirmed,
        });
        if (!data?.deleteAccount)
          throw new Error("Missing deletion confirmation");
        setDone(finishDeletion(data.deleteAccount) ? "clean" : "clearStorage");
        setEmail("");
        setCode("");
        setCooldown(0);
      } catch (error) {
        setConfirmed(false);
        setError(
          error instanceof RequestRefusedError
            ? error.message
            : "We couldn’t confirm the result. Check your connection and try again. If the code no longer works, contact support."
        );
      } finally {
        setBusy(false);
      }
    },
    [busy, code, confirmed, done, email, request, sent]
  );

  if (done) {
    return (
      <section className="space-y-4 leading-7">
        <h2
          className="text-xl font-semibold text-neutral-900"
          ref={result}
          tabIndex={-1}
        >
          Account deleted
        </h2>
        <p>
          Bubsie has deleted your account and ended server access on all your
          devices. Clear local app or browser data on other devices and remove
          any saved passkey from your password manager.
        </p>
        {done === "clearStorage" && (
          <p role="alert">
            Clear this browser’s site data too. Bubsie couldn’t remove all local
            copies.
          </p>
        )}
        <Link
          className="inline-flex min-h-11 items-center font-semibold text-primary-ink"
          href="/"
        >
          Return to Bubsie
        </Link>
      </section>
    );
  }

  return (
    <>
      <Consequences />
      <form
        className="mt-7 flex flex-col gap-4 rounded-2xl border border-neutral-200 bg-neutral-50 p-5"
        method="post"
        onSubmit={submit}
      >
        {sent ? (
          <>
            <p
              className="wrap-anywhere text-sm leading-6"
              id="code-help"
              role="status"
            >
              If there’s an account for <strong>{email}</strong>, we’ve sent a
              code. Use the latest email within 15 minutes. Check your spam
              folder if it hasn’t arrived.
            </p>
            <label className="font-semibold" htmlFor="deletion-code">
              Deletion code
              <input
                aria-describedby="code-help"
                autoComplete="one-time-code"
                className={inputClass}
                id="deletion-code"
                inputMode="numeric"
                maxLength={8}
                onChange={changeCode}
                pattern="[0-9]{8}"
                placeholder="8 digits"
                readOnly={busy}
                ref={codeField}
                required
                type="text"
                value={code}
              />
            </label>
            <label
              className="flex min-h-11 cursor-pointer items-center gap-3 text-sm font-medium leading-6"
              htmlFor="confirm-deletion"
            >
              <input
                checked={confirmed}
                className="size-5 shrink-0 accent-danger-600"
                disabled={busy}
                id="confirm-deletion"
                onChange={changeConfirmation}
                required
                type="checkbox"
              />
              I understand this permanently deletes my account and records.
            </label>
            <button
              className={`${buttonClass} bg-danger-600`}
              disabled={busy || !confirmed || !CODE.test(code)}
              type="submit"
            >
              Permanently delete account
            </button>
            <div className="flex flex-wrap items-center justify-between gap-x-3">
              <button
                className="min-h-11 text-sm font-semibold text-primary-ink disabled:text-neutral-500"
                disabled={busy || cooldown > 0}
                onClick={request}
                type="button"
              >
                {cooldown > 0
                  ? `Send again in ${cooldown}s`
                  : "Send another code"}
              </button>
              {!signedIn && (
                <button
                  className="min-h-11 text-sm font-semibold text-primary-ink"
                  disabled={busy}
                  onClick={startOver}
                  type="button"
                >
                  Change email
                </button>
              )}
            </div>
          </>
        ) : (
          <>
            <label className="font-semibold" htmlFor="account-email">
              Account email
              <input
                autoCapitalize="none"
                autoComplete="email"
                className={inputClass}
                id="account-email"
                inputMode="email"
                maxLength={254}
                onChange={changeEmail}
                placeholder="you@example.com"
                readOnly={signedIn || busy}
                required
                spellCheck={false}
                type="text"
                value={email}
              />
            </label>
            <button
              className={`${buttonClass} bg-primary-600`}
              disabled={busy}
              type="submit"
            >
              Send deletion code
            </button>
          </>
        )}
        {errorMessage && (
          <p className="text-sm font-medium text-danger-600" role="alert">
            {errorMessage}
          </p>
        )}
        {busy ? (
          <p className="text-center text-sm" role="status">
            Working…
          </p>
        ) : (
          <Link
            className="flex min-h-11 items-center justify-center text-sm font-semibold text-primary-ink"
            href="/"
          >
            Cancel
          </Link>
        )}
      </form>
    </>
  );
}
