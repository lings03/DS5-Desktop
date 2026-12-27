import { Ds5BridgeHidClient, webHidAvailable } from "@/protocol/ds5BridgeHid";
import type { DongleStatus } from "@/protocol/status";
import { WebHidTransport, type Ds5Transport } from "@/protocol/transport";
import {
  EVENT_DEVICE_CONNECTED,
  EVENT_DEVICE_DISCONNECTED,
  EVENT_STATUS,
  desktopApi,
  onDesktopEvent,
  type DesktopDeviceInfo,
  type ManagePairing,
  type DeviceDisconnectedPayload,
} from "@/desktop/api";
import { DesktopTransport } from "@/desktop/desktopTransport";

export interface DeviceAttachment {
  /** Not opened yet; the session opens it. */
  transport: Ds5Transport;
  /** Status the source already knows (the desktop backend reads it on connect). */
  status: DongleStatus | null;
  /** Desktop only. Bound to this particular verified USB attachment. */
  managePairing?: ManagePairing;
}

export interface DeviceSourceHandlers {
  attach(attachment: DeviceAttachment): void;
  /** `expected`: the dongle went away because of a command we sent (USB reconnect). */
  detach(expected: boolean): void;
  status(status: DongleStatus): void;
}

/**
 * Where the dongle comes from. The session does the protocol work; a source
 * only reports a device appearing and disappearing.
 */
export interface DeviceSource {
  /** "desktop": the app finds the dongle itself. "web": the user picks it once. */
  shell: "desktop" | "web";
  supported: boolean;
  /** The session must poll report 0xF9 for status itself. */
  pollsStatus: boolean;
  start(handlers: DeviceSourceHandlers): () => void;
  /** Web: open the WebHID picker. Must run from a user gesture. */
  request?(): Promise<void>;
}

/** Desktop: the Rust backend owns the HID handle and pushes events. */
export function createDesktopSource(): DeviceSource {
  return {
    shell: "desktop",
    supported: true,
    pollsStatus: false,
    start(handlers) {
      let current: DesktopTransport | null = null;
      let active = true;

      const attach = (info: DesktopDeviceInfo) => {
        current?.markClosed();
        current = new DesktopTransport(info);
        handlers.attach({
          transport: current,
          status: info.status,
          managePairing: (action, address) => desktopApi.managePairing(info.session, action, address),
        });
      };

      const offConnected = onDesktopEvent<DesktopDeviceInfo>(EVENT_DEVICE_CONNECTED, attach);
      const offDisconnected = onDesktopEvent<DeviceDisconnectedPayload>(EVENT_DEVICE_DISCONNECTED, (payload) => {
        if (current) {
          current.markClosed();
          current = null;
          handlers.detach(payload.expected);
        }
      });
      const offStatus = onDesktopEvent<DongleStatus>(EVENT_STATUS, handlers.status);

      void desktopApi
        .deviceInfo()
        .then((info) => {
          if (active && info && !current) {
            attach(info);
          }
        })
        .catch(() => undefined);

      return () => {
        active = false;
        offConnected();
        offDisconnected();
        offStatus();
      };
    },
  };
}

/**
 * Browser: WebHID. A device the user authorized once is reopened on its own
 * (at start-up and when it re-enumerates after a USB reconnect).
 */
export function createWebHidSource(): DeviceSource {
  let handlers: DeviceSourceHandlers | null = null;
  let current: WebHidTransport | null = null;

  const open = (device: HIDDevice) => {
    if (!handlers || current) {
      return;
    }
    current = new WebHidTransport(device);
    handlers.attach({ transport: current, status: null });
  };

  return {
    shell: "web",
    supported: webHidAvailable(),
    pollsStatus: true,
    start(nextHandlers) {
      handlers = nextHandlers;
      const hid = navigator.hid;
      if (!hid) {
        return () => undefined;
      }
      let active = true;

      const onConnect = (event: HIDConnectionEvent) => {
        if (Ds5BridgeHidClient.isSupportedDevice(event.device)) {
          open(event.device);
        }
      };
      const onDisconnect = (event: HIDConnectionEvent) => {
        if (current && current.device === event.device) {
          current = null;
          // WebHID cannot tell why; the session knows whether it asked for it.
          handlers?.detach(false);
        }
      };

      hid.addEventListener("connect", onConnect);
      hid.addEventListener("disconnect", onDisconnect);
      void Ds5BridgeHidClient.authorizedDevices()
        .then((devices) => {
          if (active && devices[0]) {
            open(devices[0]);
          }
        })
        .catch(() => undefined);

      return () => {
        active = false;
        handlers = null;
        hid.removeEventListener("connect", onConnect);
        hid.removeEventListener("disconnect", onDisconnect);
      };
    },
    async request() {
      const client = await Ds5BridgeHidClient.requestDevice();
      const transport = client.transport;
      if (transport instanceof WebHidTransport) {
        current = null;
        open(transport.device);
      }
    },
  };
}
