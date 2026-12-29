import type { SVGProps } from "react";

import { ICON_PATHS, ICON_STROKE } from "./icon-paths";
import type { IconName } from "./icon-paths";

export const Icon = ({
  name,
  ...props
}: { name: IconName } & SVGProps<SVGSVGElement>) => (
  <svg
    aria-hidden="true"
    fill="none"
    stroke="currentColor"
    strokeLinecap="round"
    strokeLinejoin="round"
    strokeWidth={ICON_STROKE}
    viewBox="0 0 24 24"
    {...props}
  >
    <path d={ICON_PATHS[name]} />
  </svg>
);
