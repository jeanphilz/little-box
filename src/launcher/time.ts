// Dates and times: "date", "time tokyo", "today + 10 days", "2027-01-01",
// "1735689600".

import { fold } from "./match";

const DAY = 86_400_000;

const NOW = ["now", "time", "date", "today", "heure", "maintenant", "aujourd'hui", "hora", "ahora", "agora", "fecha", "hoy", "hoje", "data", "الوقت", "التاريخ", "اليوم"];

/** Names that the time zone list does not know. */
const CITIES: Record<string, string> = {
  "san francisco": "America/Los_Angeles",
  seattle: "America/Los_Angeles",
  washington: "America/New_York",
  boston: "America/New_York",
  miami: "America/New_York",
  montreal: "America/Toronto",
  mexico: "America/Mexico_City",
  "rio de janeiro": "America/Sao_Paulo",
  londres: "Europe/London",
  bruxelles: "Europe/Brussels",
  bruselas: "Europe/Brussels",
  bruxelas: "Europe/Brussels",
  geneve: "Europe/Zurich",
  geneva: "Europe/Zurich",
  lisbonne: "Europe/Lisbon",
  lisboa: "Europe/Lisbon",
  moscou: "Europe/Moscow",
  athenes: "Europe/Athens",
  vienne: "Europe/Vienna",
  "le caire": "Africa/Cairo",
  alger: "Africa/Algiers",
  pekin: "Asia/Shanghai",
  beijing: "Asia/Shanghai",
  singapour: "Asia/Singapore",
  mumbai: "Asia/Kolkata",
  delhi: "Asia/Kolkata",
  tokio: "Asia/Tokyo",
  toquio: "Asia/Tokyo",
  باريس: "Europe/Paris",
  لندن: "Europe/London",
  القاهرة: "Africa/Cairo",
  دبي: "Asia/Dubai",
};

const STEPS: [string[], (date: Date, count: number) => void][] = [
  [["w", "week", "weeks", "semaine", "semaines", "semana", "semanas"], (d, n) => d.setDate(d.getDate() + 7 * n)],
  [["month", "months", "mois", "mes", "meses"], (d, n) => d.setMonth(d.getMonth() + n)],
  [["y", "year", "years", "an", "ans", "ano", "anos"], (d, n) => d.setFullYear(d.getFullYear() + n)],
  [["", "d", "j", "day", "days", "jour", "jours", "dia", "dias"], (d, n) => d.setDate(d.getDate() + n)],
];

const pad = (value: number) => String(value).padStart(2, "0");

export const isoDate = (date: Date) =>
  `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;

/** ISO 8601 week number. */
export function week(date: Date) {
  const day = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()));
  day.setUTCDate(day.getUTCDate() + 4 - (day.getUTCDay() || 7));
  const start = Date.UTC(day.getUTCFullYear(), 0, 1);
  return Math.ceil(((day.getTime() - start) / DAY + 1) / 7);
}

export type TimeAnswer =
  | { kind: "now"; date: Date }
  | { kind: "day"; date: Date; days: number }
  | { kind: "moment"; date: Date }
  | { kind: "city"; date: Date; city: string; zone: string };

function zoneOf(city: string) {
  if (CITIES[city]) return CITIES[city];
  const zones = Intl.supportedValuesOf?.("timeZone") ?? [];
  const name = (zone: string) => fold((zone.split("/").pop() ?? zone).replaceAll("_", " "));
  return zones.find((zone) => name(zone) === city) ?? (city.length > 2 ? zones.find((zone) => name(zone).startsWith(city)) : undefined);
}

/** Days between two dates, whatever the time and the clock changes. */
function daysBetween(from: Date, to: Date) {
  const utc = (date: Date) => Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  return Math.round((utc(to) - utc(from)) / DAY);
}

export function readTime(query: string, now = new Date()): TimeAnswer | null {
  const text = fold(query).trim();
  if (NOW.includes(text)) return { kind: "now", date: now };

  const iso = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(text);
  if (iso) {
    const [year, month, day] = iso.slice(1).map(Number);
    const date = new Date(year, month - 1, day);
    if (date.getMonth() !== month - 1) return null;
    return { kind: "day", date, days: daysBetween(now, date) };
  }

  if (/^\d{10}(\d{3})?$/.test(text)) {
    return { kind: "moment", date: new Date(Number(text) * (text.length === 10 ? 1000 : 1)) };
  }

  const word = NOW.find((name) => text.startsWith(name) || text.endsWith(` ${name}`));
  if (!word) return null;
  const rest = (text.startsWith(word) ? text.slice(word.length) : text.slice(0, -word.length)).trim();

  const shift = /^([+-])\s*(\d{1,5})\s*(\p{L}*)$/u.exec(rest);
  if (shift) {
    const step = STEPS.find(([names]) => names.includes(shift[3]));
    if (!step) return null;
    const date = new Date(now);
    step[1](date, Number(shift[1] + shift[2]));
    return { kind: "day", date, days: daysBetween(now, date) };
  }

  const city = rest.replace(/^(in|at|a|de|en|em|in|to|في)\s+/, "");
  // "times" or "database" are not a question about the time.
  if (!city || !text.includes(" ")) return null;
  const zone = zoneOf(city);
  return zone ? { kind: "city", date: now, city: (zone.split("/").pop() ?? zone).replaceAll("_", " "), zone } : null;
}
