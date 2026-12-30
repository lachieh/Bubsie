import { GET as apple } from "./apple-app-site-association/route";
import { GET as android } from "./assetlinks.json/route";

const getConfig = vi.hoisted(() => vi.fn());
vi.mock(import("@/lib/env"), () => ({ getConfig }));

describe("native app associations", () => {
  it("publishes a single Android target for all configured Play signers", async () => {
    const certificates = ["aa", "bb", "cc"].map((byte) =>
      Array.from({ length: 32 }, () => byte).join(":")
    );
    getConfig.mockResolvedValue({
      androidCertificateSha256: certificates.join(", "),
    });
    const response = await android();
    await expect(response.json()).resolves.toMatchObject([
      {
        target: {
          sha256_cert_fingerprints: certificates.map((value) =>
            value.toUpperCase()
          ),
        },
      },
    ]);
  });
  it("does not delegate login or link handling until deployment config is set", async () => {
    getConfig.mockResolvedValue({});
    const androidResponse = await android();
    await expect(androidResponse.json()).resolves.toStrictEqual([]);
    const appleResponse = await apple();
    await expect(appleResponse.json()).resolves.toStrictEqual({
      applinks: { details: [] },
      webcredentials: { apps: [] },
    });
  });
  it("binds app links and passkeys to the deployed Bubsie apps", async () => {
    const [older, newer] = ["ab", "cd"].map((byte) =>
      Array.from({ length: 32 }, () => byte).join(":")
    );
    getConfig.mockResolvedValue({
      appleTeamId: "ABCDE12345",
      androidCertificateSha256: `${older},${newer}`,
    });
    const appIDs = ["ABCDE12345.app.bubsie.mobile"];
    const appleResponse = await apple();
    await expect(appleResponse.json()).resolves.toStrictEqual({
      applinks: {
        details: [
          {
            appIDs,
            components: [
              "/auth/verify",
              "/auth/approve",
              "/dashboard",
              "/dashboard/join",
              "/dashboard/pump",
              "/dashboard/growth",
              "/history",
              "/history/list",
              "/history/days",
              "/history/week",
              "/history/averages",
            ].map((path) => ({ "/": path })),
          },
        ],
      },
      webcredentials: { apps: appIDs },
    });
    const androidResponse = await android();
    await expect(androidResponse.json()).resolves.toStrictEqual([
      {
        relation: [
          "delegate_permission/common.handle_all_urls",
          "delegate_permission/common.get_login_creds",
        ],
        target: {
          namespace: "android_app",
          package_name: "app.bubsie.mobile",
          sha256_cert_fingerprints: [older, newer].map((certificate) =>
            certificate?.toUpperCase()
          ),
        },
      },
    ]);
  });
});
