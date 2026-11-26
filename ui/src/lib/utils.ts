import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatMs(v: number | null): string {
  return v === null ? "—" : `${Math.round(v)} ms`;
}

export function formatCount(n: number | null): string {
  return n === null ? "—" : `${Math.round(n)}`;
}
