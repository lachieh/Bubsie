import type { Metadata } from "next";
import Link from "next/link";

import { AccountPage } from "@/components/account-page";

import { DeleteAccountForm } from "./delete-account-form";

export const metadata: Metadata = {
  title: "Delete account · Bubsie",
  description:
    "Permanently delete your Bubsie account and care records using your account email.",
};

export default function DeleteAccountPage() {
  return (
    <AccountPage title="Delete account">
      <DeleteAccountForm />
      <Link
        className="mt-6 inline-flex min-h-11 items-center text-sm font-semibold text-primary-ink underline underline-offset-4"
        href="/privacy"
      >
        Privacy policy
      </Link>
    </AccountPage>
  );
}
