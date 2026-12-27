import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "@/ui/toast";
import { normalizeConfig, type ConfigBody } from "@/protocol/config";
import type { ShortcutSlot } from "@/protocol/buttons";
import { Ds5BridgeHidClient, type SignalStrengthReport } from "@/protocol/ds5BridgeHid";
import { decodePressedButtons, resolvePhysicalButton } from "@/protocol/controllerState";
import type { DongleStatus } from "@/protocol/status";
import type { ManagePairing } from "@/desktop/api";
import type { ControllerButtonListener, ControllerInput } from "@/editors/controllerInput";
import { configAdapter } from "@/staged/adapters";
import { errorMessage, isPickerCancel } from "./errors";
import { resolveIdentity, type ControllerIdentity } from "./identity";
import { useControllerNames } from "./controllerNames";
import type { DeviceSource } from "./sources";
import { pendingUsbFields, type UsbReconnectField } from "./usbReconnect";

export type SessionPhase =
  /** WebHID is missing (non-Chromium browser). */
  | "unsupported"
  /** No dongle. Desktop: waiting for it; web: waiting for the user to connect. */
  | "idle"
  | "connecting"
  /** Attached, reading config, mapping and firmware version. */
  | "loading"
  | "ready"
  /** We asked the dongle to re-enumerate and wait for it to come back. */
  | "reconnecting";

export type BusyOperation = "savingConfig" | "savingRemap" | "savingShortcuts" | "reconnecting" | "reloading" | "managingPairing";

export interface SaveConfigResult {
  ok: boolean;
  /** Fields the firmware did not keep (read back differently), e.g. unknown to older firmware. */
  rejected: Array<keyof ConfigBody>;
}

export interface DeviceSession {
  shell: "desktop" | "web";
  phase: SessionPhase;
  /** A dongle is attached (loading or ready). */
  connected: boolean;
  productId: number | null;
  identity: ControllerIdentity | null;
  controllerNames: ReturnType<typeof useControllerNames>;
  status: DongleStatus | null;
  firmwareVersion: string | null;
  /** Values stored on the dongle; null until read. */
  config: ConfigBody | null;
  remap: readonly number[] | null;
  shortcuts: readonly ShortcutSlot[] | null;
  /** Reading the device failed; the message is already translated. */
  loadError: string | null;
  busy: BusyOperation | null;
  /** Saved USB settings the dongle has not re-enumerated with yet. */
  pendingUsbFields: UsbReconnectField[];
  /** Live buttons for capture, while a dongle is attached. */
  controllerInput: ControllerInput | null;
  connect(): Promise<void>;
  reload(): Promise<void>;
  saveConfig(next: ConfigBody): Promise<SaveConfigResult>;
  saveRemap(next: readonly number[]): Promise<boolean>;
  saveShortcuts(next: readonly ShortcutSlot[]): Promise<boolean>;
  reconnectUsb(): Promise<boolean>;
  managePairing: ManagePairing | null;
}

const STATUS_POLL_MS = 5_000;
/** How long to wait for the dongle to come back after a USB reconnect. */
const RECONNECT_TIMEOUT_MS = 15_000;

/**
 * `overlayRemap`: the remap table a game profile's runtime overlay applies
 * right now (see `activeOverlayRemap`), or null when the stored table applies.
 * Captures undo whichever table the dongle actually used on the report.
 */
export function useDeviceSession(source: DeviceSource, overlayRemap: readonly number[] | null = null): DeviceSession {
  const { t } = useTranslation();
  const [phase, setPhase] = useState<SessionPhase>(source.supported ? "idle" : "unsupported");
  const [client, setClient] = useState<Ds5BridgeHidClient | null>(null);
  const [status, setStatus] = useState<DongleStatus | null>(null);
  const [firmwareVersion, setFirmwareVersion] = useState<string | null>(null);
  const [config, setConfig] = useState<ConfigBody | null>(null);
  const [enumeratedConfig, setEnumeratedConfig] = useState<ConfigBody | null>(null);
  const [remap, setRemap] = useState<number[] | null>(null);
  const [shortcuts, setShortcuts] = useState<ShortcutSlot[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [busy, setBusy] = useState<BusyOperation | null>(null);
  const [managePairing, setManagePairing] = useState<ManagePairing | null>(null);

  const clientRef = useRef<Ds5BridgeHidClient | null>(null);
  const generation = useRef(0);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const reconnectTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const remapRef = useRef<number[] | null>(null);
  const overlayRemapRef = useRef<readonly number[] | null>(overlayRemap);
  const tRef = useRef(t);

  useEffect(() => {
    tRef.current = t;
  }, [t]);

  useEffect(() => {
    remapRef.current = remap;
  }, [remap]);

  useEffect(() => {
    overlayRemapRef.current = overlayRemap;
  }, [overlayRemap]);

  /** Device transactions never interleave (a status poll between a SET and its read-back). */
  const enqueue = useCallback(<R,>(task: () => Promise<R>): Promise<R> => {
    const run = queue.current.then(task, task);
    queue.current = run.catch(() => undefined);
    return run;
  }, []);

  const reportError = useCallback((cause: unknown, id?: string) => {
    toast.error(errorMessage(cause, tRef.current), id ? { id } : undefined);
  }, []);

  const clearReconnectTimer = () => {
    if (reconnectTimer.current !== null) {
      clearTimeout(reconnectTimer.current);
      reconnectTimer.current = null;
    }
  };

  const pollStatus = useCallback(
    async (target: Ds5BridgeHidClient, gen: number) => {
      try {
        const report = await enqueue(() => target.readSignalStrength());
        if (generation.current === gen) {
          setStatus(report.status ?? legacyStatus(report));
        }
      } catch {
        // A missed poll is not worth a message; the next one will tell.
      }
    },
    [enqueue],
  );

  const loadAll = useCallback(
    async (target: Ds5BridgeHidClient, gen: number): Promise<unknown | null> => {
      let firstError: unknown = null;
      const step = async <R,>(read: () => Promise<R>, apply: (value: R) => void) => {
        if (generation.current !== gen) {
          return;
        }
        try {
          const value = await enqueue(read);
          if (generation.current === gen) {
            apply(value);
          }
        } catch (cause) {
          firstError ??= cause;
        }
      };

      await step(() => target.readFirmwareVersion(), setFirmwareVersion);
      await step(
        async () => normalizeConfig(await target.readConfig()),
        (value) => {
          setConfig(value);
          setEnumeratedConfig((current) => current ?? value);
        },
      );
      await step(() => target.readButtonRemap(), setRemap);
      await step(() => target.readShortcuts(), setShortcuts);
      if (generation.current === gen && source.pollsStatus) {
        await pollStatus(target, gen);
      }
      return firstError;
    },
    [enqueue, pollStatus, source.pollsStatus],
  );

  // Attach / detach as the source reports the dongle.
  useEffect(() => {
    const resetData = () => {
      clientRef.current = null;
      setClient(null);
      setStatus(null);
      setManagePairing(null);
      setFirmwareVersion(null);
      setConfig(null);
      setEnumeratedConfig(null);
      setRemap(null);
      setShortcuts(null);
      setLoadError(null);
    };

    const stop = source.start({
      attach: ({ transport, status: initialStatus, managePairing: manage }) => {
        const gen = ++generation.current;
        const target = new Ds5BridgeHidClient(transport, () => generation.current === gen);
        // A pending transfer on the previous connection must not block a new one.
        queue.current = Promise.resolve();
        clearReconnectTimer();
        resetData();
        setBusy(null);
        setStatus(initialStatus);
        if (manage && source.shell === "desktop") {
          const run: ManagePairing = async (action, address) => {
            if (generation.current !== gen) return;
            setBusy("managingPairing");
            try {
              await enqueue(() => {
                if (generation.current !== gen) return Promise.reject(new Error("deviceClosed"));
                return manage(action, address);
              });
              if (generation.current === gen) toast.success(tRef.current(`pairings.sent.${action}`));
            } catch (cause) {
              if (generation.current === gen) {
                toast.error(tRef.current(String(cause) === "pairingChanged" ? "pairings.changed" : "pairings.failed"));
              }
            } finally {
              if (generation.current === gen) setBusy(null);
            }
          };
          setManagePairing(() => run);
        }
        setPhase("connecting");

        void (async () => {
          try {
            await target.open();
          } catch (cause) {
            if (generation.current === gen) {
              setPhase("idle");
              reportError(cause, "device-open");
            }
            return;
          }
          if (generation.current !== gen) {
            return;
          }
          clientRef.current = target;
          setClient(target);
          setPhase("loading");
          const failure = await loadAll(target, gen);
          if (generation.current !== gen) {
            return;
          }
          if (failure) {
            setLoadError(errorMessage(failure, tRef.current));
            reportError(failure, "device-load");
          }
          setPhase("ready");
        })();
      },
      detach: (expected) => {
        generation.current += 1;
        const awaitingReturn = expected || reconnectTimer.current !== null;
        resetData();
        setBusy(null);
        if (awaitingReturn) {
          setPhase("reconnecting");
          clearReconnectTimer();
          reconnectTimer.current = setTimeout(() => {
            reconnectTimer.current = null;
            setPhase((current) => (current === "reconnecting" ? "idle" : current));
          }, RECONNECT_TIMEOUT_MS);
        } else {
          setPhase(source.supported ? "idle" : "unsupported");
        }
      },
      status: (next) => setStatus(next),
    });

    return () => {
      stop();
      clearReconnectTimer();
      generation.current += 1;
    };
  }, [loadAll, reportError, source]);

  // WebHID has no backend polling for us.
  useEffect(() => {
    if (!client || !source.pollsStatus) {
      return;
    }
    const gen = generation.current;
    const id = window.setInterval(() => void pollStatus(client, gen), STATUS_POLL_MS);
    return () => window.clearInterval(id);
  }, [client, pollStatus, source.pollsStatus]);

  const listeners = useRef(new Set<ControllerButtonListener>());
  const stopInput = useRef<(() => void) | null>(null);

  useEffect(
    () => () => {
      stopInput.current?.();
      stopInput.current = null;
      listeners.current.clear();
    },
    [client],
  );

  const controllerInput = useMemo<ControllerInput | null>(() => {
    if (!client) {
      return null;
    }
    return {
      subscribe(listener) {
        listeners.current.add(listener);
        // Input reports arrive at the polling rate, so the stream only runs
        // while something listens.
        stopInput.current ??= client.transport.subscribeInputReports((reportId, data) => {
          const reported = decodePressedButtons(reportId, data);
          if (!reported) {
            return;
          }
          // The dongle remaps the report (with a profile's overlay table while
          // one is active, else the stored one); captures want the physical button.
          const table = overlayRemapRef.current ?? remapRef.current;
          const pressed = table ? reported.map((button) => resolvePhysicalButton(button, table)) : reported;
          listeners.current.forEach((entry) => entry(pressed));
        });
        return () => {
          listeners.current.delete(listener);
          if (listeners.current.size === 0) {
            stopInput.current?.();
            stopInput.current = null;
          }
        };
      },
      beginCapture() {
        void enqueue(() => client.startShortcutLearning()).catch(() => undefined);
      },
    };
  }, [client, enqueue]);

  const connect = useCallback(async () => {
    if (!source.request) {
      return;
    }
    try {
      await source.request();
    } catch (cause) {
      if (!isPickerCancel(cause)) {
        reportError(cause, "device-connect");
      }
    }
  }, [reportError, source]);

  const reload = useCallback(async () => {
    const target = clientRef.current;
    if (!target) {
      return;
    }
    const gen = generation.current;
    setBusy("reloading");
    const failure = await loadAll(target, gen);
    if (generation.current === gen) {
      setBusy(null);
      setLoadError(failure ? errorMessage(failure, tRef.current) : null);
      if (failure) {
        reportError(failure, "device-load");
      }
    }
  }, [loadAll, reportError]);

  // The staged draft becomes clean only after the whole transaction, including
  // the flash write, succeeds on the same connection.
  const save = useCallback(
    async <V,>(operation: BusyOperation, write: (target: Ds5BridgeHidClient) => Promise<V>, apply: (value: V) => void) => {
      const target = clientRef.current;
      if (!target) {
        return null;
      }
      const gen = generation.current;
      setBusy(operation);
      try {
        const stored = await enqueue(() => write(target));
        if (generation.current !== gen) {
          return null;
        }
        apply(stored);
        return stored;
      } catch (cause) {
        if (generation.current === gen) {
          reportError(cause, operation);
        }
        return null;
      } finally {
        if (generation.current === gen) {
          setBusy(null);
        }
      }
    },
    [enqueue, reportError],
  );

  const saveConfig = useCallback(
    async (next: ConfigBody): Promise<SaveConfigResult> => {
      const requested = normalizeConfig(next);
      const applied = await save("savingConfig", async (target) => {
        const value = normalizeConfig(await target.applyConfig(requested));
        await target.saveToFlash();
        return value;
      }, setConfig);
      return applied
        ? { ok: true, rejected: configAdapter.diff(requested, applied) as Array<keyof ConfigBody> }
        : { ok: false, rejected: [] };
    },
    [save],
  );

  const saveRemap = useCallback(
    async (next: readonly number[]) =>
      (await save("savingRemap", (target) => target.applyButtonRemap(next), setRemap)) !== null,
    [save],
  );

  const saveShortcuts = useCallback(
    async (next: readonly ShortcutSlot[]) =>
      (await save("savingShortcuts", (target) => target.applyShortcuts(next), setShortcuts)) !== null,
    [save],
  );

  const reconnectUsb = useCallback(async () => {
    const target = clientRef.current;
    if (!target) {
      return false;
    }
    const gen = generation.current;
    setBusy("reconnecting");
    clearReconnectTimer();
    reconnectTimer.current = setTimeout(() => {
      // The dongle never went away (or never came back).
      reconnectTimer.current = null;
      if (generation.current === gen) {
        setBusy(null);
      }
      setPhase((current) => (current === "reconnecting" ? "idle" : current));
    }, RECONNECT_TIMEOUT_MS);
    try {
      await enqueue(() => target.reconnectUsb());
      return true;
    } catch (cause) {
      // The dongle may drop off the bus before the write completes.
      await new Promise((resolve) => setTimeout(resolve, 300));
      if (generation.current !== gen) {
        return true;
      }
      clearReconnectTimer();
      setBusy(null);
      reportError(cause, "reconnect");
      return false;
    }
  }, [enqueue, reportError]);

  const identity = useMemo(
    () => resolveIdentity(client?.transport.productId ?? null, status),
    [client, status],
  );
  const pending = useMemo(() => pendingUsbFields(enumeratedConfig, config), [config, enumeratedConfig]);
  const controllerNames = useControllerNames(status?.pairings, identity);

  return {
    shell: source.shell,
    phase,
    connected: phase === "loading" || phase === "ready",
    productId: client?.transport.productId ?? null,
    identity,
    controllerNames,
    status,
    firmwareVersion,
    config,
    remap,
    shortcuts,
    loadError,
    busy,
    pendingUsbFields: pending,
    controllerInput,
    connect,
    reload,
    saveConfig,
    saveRemap,
    saveShortcuts,
    reconnectUsb,
    managePairing,
  };
}

/** Status for firmware without the extended 0xF9 layout: RSSI and audio only. */
function legacyStatus(report: SignalStrengthReport): DongleStatus {
  return {
    statusVersion: 0,
    source: "legacyInput",
    rssi: report.rssi,
    audio: report.audioActivity
      ? { micActive: report.audioActivity.micActive, speakerActive: report.audioActivity.speakerActive }
      : null,
    link: null,
    battery: null,
    plug: null,
    runtime: null,
  };
}
