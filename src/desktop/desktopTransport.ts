import type { Ds5Transport, InputReportListener } from "../protocol/transport";
import {
  EVENT_INPUT_REPORT,
  desktopApi,
  onDesktopEvent,
  type DesktopDeviceInfo,
  type InputReportPayload,
} from "./api";

/** What the transport needs from the backend; injectable for tests. */
export interface DesktopBackend {
  getFeature(reportId: number): Promise<number[]>;
  setFeature(reportId: number, data: number[]): Promise<void>;
  startInputReports(): Promise<void>;
  stopInputReports(): Promise<void>;
  onInputReport(handler: (payload: InputReportPayload) => void): () => void;
}

export const tauriBackend: DesktopBackend = {
  getFeature: desktopApi.getFeature,
  setFeature: desktopApi.setFeature,
  startInputReports: desktopApi.startInputReports,
  stopInputReports: desktopApi.stopInputReports,
  onInputReport: (handler) => onDesktopEvent<InputReportPayload>(EVENT_INPUT_REPORT, handler),
};

// The backend stops an input stream nobody renewed, so a reloaded page
// cannot leave it running.
export const INPUT_STREAM_RENEW_MS = 15_000;

/**
 * Forwards feature reports to the Rust device worker, which owns the handle,
 * verified it is a DS5Dongle, enforces the report allow-list and waits after
 * each SET_REPORT. There is no open step: the backend only reports a device
 * once it is open and verified.
 */
export class DesktopTransport implements Ds5Transport {
  readonly kind = "desktop";
  readonly settlesWrites = true;
  readonly productId: number;
  readonly productName: string;
  private closed = false;
  private readonly listeners = new Set<InputReportListener>();
  private stopForwarding: (() => void) | null = null;
  private renewTimer: ReturnType<typeof setInterval> | null = null;

  constructor(
    info: Pick<DesktopDeviceInfo, "productId" | "productName">,
    private readonly backend: DesktopBackend = tauriBackend,
  ) {
    this.productId = info.productId;
    this.productName = info.productName;
  }

  get opened(): boolean {
    return !this.closed;
  }

  async open(): Promise<void> {
    if (this.closed) {
      throw new Error("deviceClosed");
    }
  }

  async close(): Promise<void> {
    this.markClosed();
  }

  /** Called when the backend reports the device gone. */
  markClosed(): void {
    this.closed = true;
    this.listeners.clear();
    this.stopStream(false);
  }

  async receiveFeatureReport(reportId: number): Promise<DataView> {
    const bytes = await this.call(() => this.backend.getFeature(reportId));
    return new DataView(Uint8Array.from(bytes).buffer);
  }

  async sendFeatureReport(reportId: number, data: Uint8Array<ArrayBuffer>): Promise<void> {
    await this.call(() => this.backend.setFeature(reportId, Array.from(data)));
  }

  subscribeInputReports(listener: InputReportListener): () => void {
    if (this.closed) {
      return () => undefined;
    }

    this.listeners.add(listener);
    if (this.listeners.size === 1) {
      this.startStream();
    }

    return () => {
      if (this.listeners.delete(listener) && this.listeners.size === 0) {
        this.stopStream(true);
      }
    };
  }

  private startStream() {
    this.stopForwarding = this.backend.onInputReport((payload) => {
      const view = new DataView(Uint8Array.from(payload.data).buffer);
      this.listeners.forEach((listener) => listener(payload.reportId, view));
    });
    void this.backend.startInputReports().catch(() => undefined);
    this.renewTimer = setInterval(() => {
      void this.backend.startInputReports().catch(() => undefined);
    }, INPUT_STREAM_RENEW_MS);
  }

  private stopStream(notifyBackend: boolean) {
    if (this.renewTimer !== null) {
      clearInterval(this.renewTimer);
      this.renewTimer = null;
    }
    if (this.stopForwarding) {
      this.stopForwarding();
      this.stopForwarding = null;
      if (notifyBackend) {
        void this.backend.stopInputReports().catch(() => undefined);
      }
    }
  }

  private async call<T>(operation: () => Promise<T>): Promise<T> {
    if (this.closed) {
      throw new Error("deviceClosed");
    }

    try {
      return await operation();
    } catch (cause) {
      // Tauri rejects with the command's error string.
      throw cause instanceof Error ? cause : new Error(String(cause));
    }
  }
}
