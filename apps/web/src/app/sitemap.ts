import type { MetadataRoute } from "next";

import { getConfig } from "@/lib/env";
import { publicPages } from "@/lib/public-pages";

export const dynamic = "force-dynamic";

export default async function sitemap(): Promise<MetadataRoute.Sitemap> {
  const { origin } = await getConfig();
  return origin ? publicPages.map((path) => ({ url: origin + path })) : [];
}
