import type { NextConfig } from "next";

import appRoutes from "./src/lib/app-routes.json" with { type: "json" };

// Public config is served at runtime from /.well-known/config, so one image
// works for any deployment. Nothing environment-specific is baked into the build.
const nextConfig: NextConfig = {
  output: "standalone",
  // The app is one static document that reads its own address.
  rewrites() {
    return Promise.resolve(
      appRoutes.map((source) => ({ destination: "/rune/index.html", source }))
    );
  },
  transpilePackages: [
    "@bubsie/db",
    "@bubsie/standard-config",
    "@bubsie/zpages",
  ],
  turbopack: {
    rules: {
      "**/config.ts": {
        as: "*.ts",
        condition: { not: "foreign" },
        loaders: ["@bubsie/standard-config/loader"],
      },
    },
  },
};

export default nextConfig;
