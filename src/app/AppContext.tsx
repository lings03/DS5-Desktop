import { createContext, useContext } from "react";
import type { ThemeMode, ResolvedTheme } from "@/hooks/useTheme";
import type { Route } from "./routes";

export interface AppContextValue {
  theme: ThemeMode;
  resolvedTheme: ResolvedTheme;
  setTheme: (mode: ThemeMode) => void;
  route: Route;
  navigate: (route: Route) => void;
}

export const AppContext = createContext<AppContextValue | null>(null);

export function useApp(): AppContextValue {
  const value = useContext(AppContext);
  if (!value) {
    throw new Error("useApp outside AppContext");
  }
  return value;
}
