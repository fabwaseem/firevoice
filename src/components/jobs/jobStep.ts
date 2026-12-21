/** "Step 2 of 5" for a job, or null when there is nothing worth saying. Some jobs (engine installs) report how far
 * they are as a fraction of their stages (0.26 of the way through the first of 2): that is "Step 1 of 2", never the
 * raw number. A job of one step says nothing: its progress bar already shows how far it is. */
export function jobStep(step?: number | null, steps?: number | null): { at: number; of: number } | null {
  if (step == null || steps == null || !Number.isFinite(step) || !Number.isFinite(steps) || steps <= 1) return null;
  const of = Math.round(steps);
  const at = Number.isInteger(step) ? step : Math.floor(step) + 1;
  return { at: Math.min(Math.max(at, 1), of), of };
}
