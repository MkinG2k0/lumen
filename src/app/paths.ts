import { isMode, type Mode } from "@shared/model/types";

export function tabPath(mode: Mode) {
  return `/main/${mode}`;
}

export function tabFromPathname(pathname: string): Mode | null {
  const match = /^\/main\/([^/]+)\/?$/.exec(pathname);
  const name = match?.[1];
  if (!name || !isMode(name)) return null;
  return name;
}
