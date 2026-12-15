import type { LiveEvent, Platform } from "./types";

export type FeedFilter = "all" | Platform;

export const platformOf = (ev: LiveEvent): Platform => ev.platform ?? "tiktok";

export function filterEvents(events: LiveEvent[], filter: FeedFilter): LiveEvent[] {
  return filter === "all" ? events : events.filter((e) => platformOf(e) === filter);
}

export function countByPlatform(events: LiveEvent[]): Record<Platform, number> {
  const out: Record<Platform, number> = { tiktok: 0, twitch: 0 };
  for (const e of events) out[platformOf(e)] += 1;
  return out;
}

/** Eventos posteriores a `id`. Si `id` ya salió de la lista (tiene tope), cuentan todos. */
export function unseenAfter(events: LiveEvent[], id: string | null): number {
  if (id === null) return 0;
  const i = events.findIndex((e) => e.id === id);
  return i === -1 ? events.length : events.length - 1 - i;
}
