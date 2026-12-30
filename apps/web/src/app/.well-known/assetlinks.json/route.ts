import { getConfig } from "@/lib/env";

export const dynamic = "force-dynamic";

export const GET = async () => {
  const { androidCertificateSha256 } = await getConfig();
  if (!androidCertificateSha256) return Response.json([]);
  return Response.json([
    {
      relation: [
        "delegate_permission/common.handle_all_urls",
        "delegate_permission/common.get_login_creds",
      ],
      target: {
        namespace: "android_app",
        package_name: "app.bubsie.mobile",
        sha256_cert_fingerprints: androidCertificateSha256
          .split(",")
          .map((fingerprint) => fingerprint.trim().toUpperCase()),
      },
    },
  ]);
};
