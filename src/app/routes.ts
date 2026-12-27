import { useCallback, useEffect, useState } from "react";
import { Bluetooth, Cpu, Gamepad2, House, Info, Keyboard, Layers, Settings, Usb, type LucideIcon } from "lucide-react";

export const ROUTES = ["overview", "profiles", "buttons", "shortcuts", "dongle", "pairings", "firmware", "settings", "about"] as const;
export type Route = (typeof ROUTES)[number];

export interface NavItem {
  route: Route;
  icon: LucideIcon;
  /** i18n key of the label. */
  label: string;
}

/** Main navigation, top to bottom. Settings and About sit apart, below a divider. */
export const NAV_MAIN: readonly NavItem[] = [
  { route: "overview", icon: House, label: "nav.overview" },
  { route: "profiles", icon: Layers, label: "nav.profiles" },
  { route: "buttons", icon: Gamepad2, label: "nav.buttons" },
  { route: "shortcuts", icon: Keyboard, label: "nav.shortcuts" },
  { route: "dongle", icon: Usb, label: "nav.dongle" },
  { route: "pairings", icon: Bluetooth, label: "pairings.title" },
  { route: "firmware", icon: Cpu, label: "updates.firmware.title" },
];

export const NAV_APP: readonly NavItem[] = [
  { route: "settings", icon: Settings, label: "nav.settings" },
  { route: "about", icon: Info, label: "nav.about" },
];

export function isRoute(value: string): value is Route {
  return (ROUTES as readonly string[]).includes(value);
}

export function routeFromHash(hash: string): Route {
  const value = hash.replace(/^#\/?/, "");
  return isRoute(value) ? value : "overview";
}

export function hrefFor(route: Route): string {
  return `#/${route}`;
}

/** Hash routing: survives a reload and works from file:// and the Tauri asset host alike. */
export function useRoute(): [Route, (route: Route) => void] {
  const [route, setRoute] = useState<Route>(() => routeFromHash(window.location.hash));

  useEffect(() => {
    const onChange = () => setRoute(routeFromHash(window.location.hash));
    window.addEventListener("hashchange", onChange);
    return () => window.removeEventListener("hashchange", onChange);
  }, []);

  const navigate = useCallback((next: Route) => {
    if (window.location.hash !== hrefFor(next)) {
      window.location.hash = hrefFor(next);
    }
    setRoute(next);
  }, []);

  return [route, navigate];
}
