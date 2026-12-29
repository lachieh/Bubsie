import Link from "next/link";

export const AccountLinks = () => (
  <nav
    aria-label="Account and privacy"
    className="mt-6 flex flex-wrap justify-center gap-x-6 text-sm font-medium text-primary-ink"
  >
    <Link className="flex min-h-11 items-center" href="/privacy">
      Privacy policy
    </Link>
    <Link className="flex min-h-11 items-center" href="/account/delete">
      Delete account
    </Link>
  </nav>
);
