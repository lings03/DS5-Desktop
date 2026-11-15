import { createContext, useContext, type ReactNode } from "react";
import { configAdapter, remapAdapter, shortcutsAdapter } from "@/staged/adapters";
import { useStaged, type Staged } from "@/staged/useStaged";
import type { ConfigBody } from "@/protocol/config";
import type { ShortcutSlot } from "@/protocol/buttons";
import type { DeviceSource } from "./sources";
import { useDeviceSession, type DeviceSession } from "./useDeviceSession";

export interface Drafts {
  config: Staged<ConfigBody>;
  remap: Staged<readonly number[]>;
  shortcuts: Staged<readonly ShortcutSlot[]>;
}

const SessionContext = createContext<DeviceSession | null>(null);
const DraftsContext = createContext<Drafts | null>(null);

/**
 * The device session plus the drafts of the three editable stores. Drafts live
 * here rather than in the pages, so switching pages never drops an edit.
 */
export function DeviceProvider({ source, children }: { source: DeviceSource; children: ReactNode }) {
  const session = useDeviceSession(source);
  const config = useStaged(session.config, configAdapter);
  const remap = useStaged(session.remap, remapAdapter);
  const shortcuts = useStaged(session.shortcuts, shortcutsAdapter);

  return (
    <SessionContext.Provider value={session}>
      <DraftsContext.Provider value={{ config, remap, shortcuts }}>{children}</DraftsContext.Provider>
    </SessionContext.Provider>
  );
}

export function useDevice(): DeviceSession {
  const session = useContext(SessionContext);
  if (!session) {
    throw new Error("useDevice outside DeviceProvider");
  }
  return session;
}

export function useDrafts(): Drafts {
  const drafts = useContext(DraftsContext);
  if (!drafts) {
    throw new Error("useDrafts outside DeviceProvider");
  }
  return drafts;
}
