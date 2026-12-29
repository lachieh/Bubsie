import growthTables from "./growth-tables.json";

interface PercentilePoint {
  days: number;
  p3: number;
  p15: number;
  p50: number;
  p85: number;
  p97: number;
}

interface MetricTable {
  boys: PercentilePoint[];
  girls: PercentilePoint[];
}

/* ── Public API ──────────────────────────────────────────────── */

export type GrowthMetric = "weight" | "length" | "head";
export type PercentileKey = "p3" | "p15" | "p50" | "p85" | "p97";
export type ReferenceSex = "boys" | "girls";
export type { PercentilePoint };

export const WHO_MAX_AGE_DAYS = 730;

const TABLES: Record<GrowthMetric, MetricTable> = growthTables;

export function referenceSexFor(gender: string | null): ReferenceSex | null {
  if (gender === "male") return "boys";
  if (gender === "female") return "girls";
  return null;
}

export function getPercentileData(
  metric: GrowthMetric,
  gender: string | null
): PercentilePoint[] | null {
  const sex = referenceSexFor(gender);
  return sex ? TABLES[metric][sex] : null;
}

export function interpolatePercentile(
  data: PercentilePoint[],
  ageDays: number,
  key: PercentileKey
): number {
  const [first] = data;
  if (ageDays <= first.days) return first[key];
  const lastIdx = data.length - 1;
  if (ageDays >= data[lastIdx].days) return data[lastIdx][key];

  for (let i = 1; i < data.length; i += 1) {
    if (ageDays <= data[i].days) {
      const prev = data[i - 1];
      const curr = data[i];
      const ratio = (ageDays - prev.days) / (curr.days - prev.days);
      return prev[key] + ratio * (curr[key] - prev[key]);
    }
  }
  return data[lastIdx][key];
}

export interface PercentilePosition {
  kind: "below" | "within" | "above";
  percentile: number;
}

export function percentilePosition(
  data: PercentilePoint[],
  ageDays: number,
  value: number
): PercentilePosition | null {
  if (ageDays < 0 || ageDays > WHO_MAX_AGE_DAYS) return null;

  const p3 = interpolatePercentile(data, ageDays, "p3");
  const p15 = interpolatePercentile(data, ageDays, "p15");
  const p50 = interpolatePercentile(data, ageDays, "p50");
  const p85 = interpolatePercentile(data, ageDays, "p85");
  const p97 = interpolatePercentile(data, ageDays, "p97");

  if (value < p3) return { kind: "below", percentile: 3 };
  if (value > p97) return { kind: "above", percentile: 97 };

  let percentile = 97;
  if (value <= p15) percentile = 3 + ((value - p3) / (p15 - p3)) * 12;
  else if (value <= p50) percentile = 15 + ((value - p15) / (p50 - p15)) * 35;
  else if (value <= p85) percentile = 50 + ((value - p50) / (p85 - p50)) * 35;
  else percentile = 85 + ((value - p85) / (p97 - p85)) * 12;
  return { kind: "within", percentile };
}

export function formatPercentile(percentile: number): string {
  const v = Math.round(percentile);
  const mod100 = v % 100;
  if (mod100 >= 11 && mod100 <= 13) return `${v}th`;
  const mod10 = v % 10;
  if (mod10 === 1) return `${v}st`;
  if (mod10 === 2) return `${v}nd`;
  if (mod10 === 3) return `${v}rd`;
  return `${v}th`;
}
