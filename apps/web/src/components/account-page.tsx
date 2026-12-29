import Image from "next/image";
import Link from "next/link";
import type { ReactNode } from "react";

export const AccountPage = ({
  children,
  title,
}: {
  children: ReactNode;
  title: string;
}) => (
  <main className="h-dvh overflow-y-auto bg-surface text-neutral-700">
    <div className="mx-auto max-w-2xl px-6 pt-[max(1.5rem,env(safe-area-inset-top))] pb-[max(4rem,env(safe-area-inset-bottom))] sm:px-10">
      <Link
        aria-label="Bubsie home"
        className="flex min-h-11 w-fit items-center gap-3 rounded-xl font-serif text-2xl text-neutral-900"
        href="/"
      >
        <Image
          alt=""
          className="rounded-[10px]"
          height={36}
          src="/icons/icon.svg"
          width={36}
        />
        Bubsie
      </Link>
      <h1 className="mt-10 mb-4 text-balance font-serif text-5xl leading-none tracking-tight text-neutral-900 sm:text-6xl">
        {title}
      </h1>
      {children}
    </div>
  </main>
);
