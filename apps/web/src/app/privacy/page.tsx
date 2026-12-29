import type { Metadata } from "next";
import Link from "next/link";

import { AccountPage } from "@/components/account-page";
import policy from "@/lib/privacy.json";

export const metadata: Metadata = {
  description:
    "How Bubsie handles account details, family logs, growth measurements and account deletion.",
  title: "Privacy policy · Bubsie",
};

export default function PrivacyPage() {
  return (
    <AccountPage title="Privacy policy">
      <p className="mb-6 text-sm text-neutral-500">
        Last updated {policy.updated}
      </p>
      <p className="text-lg leading-relaxed">{policy.intro}</p>
      <nav
        aria-label="Account help"
        className="mt-4 flex flex-wrap gap-x-6 text-sm font-semibold text-primary-ink"
      >
        <Link
          className="flex min-h-11 items-center underline underline-offset-4"
          href="/account/delete"
        >
          Delete account
        </Link>
        <a
          className="flex min-h-11 items-center underline underline-offset-4"
          href={`mailto:${policy.contact}`}
        >
          Contact support
        </a>
      </nav>
      {policy.sections.map(({ title, paragraphs }) => (
        <section className="mt-9 space-y-3" key={title}>
          <h2 className="text-xl font-semibold text-neutral-900">{title}</h2>
          {paragraphs.map((paragraph) => (
            <p className="leading-7" key={paragraph}>
              {paragraph}
            </p>
          ))}
        </section>
      ))}
      <a
        className="mt-2 inline-flex min-h-11 items-center font-semibold text-primary-ink underline underline-offset-4"
        href={`mailto:${policy.contact}`}
      >
        {policy.contact}
      </a>
    </AccountPage>
  );
}
