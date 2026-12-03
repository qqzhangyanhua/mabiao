import { ApiError } from "../api/client";

/** 管理页按每百万 token 填写，接口仍存每 token 的价格。 */

export const TOKENS_PER_MILLION = 1_000_000;

export const RATE_FIELDS = [
  "input",
  "output",
  "cache_read",
  "cache_creation",
  "cache_creation_1h",
  "input_above_200k",
  "output_above_200k",
  "cache_read_above_200k",
  "cache_creation_above_200k",
  "cache_creation_1h_above_200k",
] as const;

export type RateField = (typeof RATE_FIELDS)[number];

export interface TokenRates {
  input: number;
  output: number;
  cache_read: number;
  cache_creation: number;
  cache_creation_1h?: number;
  input_above_200k?: number;
  output_above_200k?: number;
  cache_read_above_200k?: number;
  cache_creation_above_200k?: number;
  cache_creation_1h_above_200k?: number;
}

export function rateOf(rates: TokenRates, field: RateField): number {
  return rates[field] ?? 0;
}

export function perMillionToPerToken(value: number): number {
  return value / TOKENS_PER_MILLION;
}

export function perTokenToPerMillion(value: number | null | undefined): number {
  return (value ?? 0) * TOKENS_PER_MILLION;
}

export function formatPerMillion(perToken: number | null | undefined): string {
  const millions = perTokenToPerMillion(perToken);
  if (millions === 0) return "0";
  return millions.toFixed(6).replace(/\.?0+$/, "");
}

export function parsePerMillion(raw: string): number {
  const text = raw.trim();
  if (text === "") return 0;
  const value = Number(text);
  if (!Number.isFinite(value)) {
    throw new ApiError(0, "price_not_a_number", "单价要是数字");
  }
  return perMillionToPerToken(value);
}
