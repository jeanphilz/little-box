// When something was copied, for the clipboard and the launcher.

/** "14:32" today, "24 Dec, 14:32" before, with the year when it is another one. */
export function copyTime(at: number, now = new Date()) {
  const date = new Date(at);
  const language = document.documentElement.lang;
  const time = { hour: "2-digit", minute: "2-digit" } as const;
  if (date.toDateString() === now.toDateString()) return new Intl.DateTimeFormat(language, time).format(date);
  const year = date.getFullYear() === now.getFullYear() ? undefined : "numeric";
  return new Intl.DateTimeFormat(language, { day: "numeric", month: "short", year, ...time }).format(date);
}
