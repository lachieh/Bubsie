import { getConfig } from "@/lib/env";

export const dynamic = "force-dynamic";

const paths = [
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
  "/rune",
];

export const GET = async () => {
  const { appleTeamId } = await getConfig();
  const appIDs = appleTeamId ? [`${appleTeamId}.app.bubsie.mobile`] : [];
  const components = paths.map((path) => ({ "/": path }));
  return Response.json({
    applinks: { details: appleTeamId ? [{ appIDs, components }] : [] },
    webcredentials: { apps: appIDs },
  });
};
