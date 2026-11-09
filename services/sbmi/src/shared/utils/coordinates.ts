/**
 * Rounds a latitude / longitude to 6 decimals (about 10 cm). Removes floating point noise of stored values, e.g.
 * 50.684000000000005 becomes 50.684.
 */
export function roundCoordinate(value: number): number {
  return Number(value.toFixed(6))
}
