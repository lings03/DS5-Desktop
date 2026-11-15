/**
 * The byte pipe Ds5BridgeHidClient talks through. The browser build uses
 * WebHID; the desktop build forwards the same calls to the Rust backend, which
 * owns the device handle and enforces its own report allow-list.
 */
export interface Ds5Transport {
  readonly kind: "webhid" | "desktop";
  readonly productId: number;
  readonly productName: string;
  readonly opened: boolean;
  /**
   * True when sendFeatureReport only resolves after the device had time to
   * process the SET_REPORT, so the client does not need to wait again.
   */
  readonly settlesWrites: boolean;
  open(): Promise<void>;
  close(): Promise<void>;
  /**
   * Returns the report as Chromium's WebHID does for numbered reports: the
   * report id followed by the payload. The decoders accept either form.
   */
  receiveFeatureReport(reportId: number): Promise<DataView>;
  /** `data` is the payload, without the report id. */
  sendFeatureReport(reportId: number, data: Uint8Array<ArrayBuffer>): Promise<void>;
  /**
   * Input reports, as (report id, payload without the id). Returns an
   * unsubscribe function. The desktop backend only forwards report 0x01 and
   * only when the button bytes change.
   */
  subscribeInputReports(listener: InputReportListener): () => void;
}

export type InputReportListener = (reportId: number, data: DataView) => void;

export class WebHidTransport implements Ds5Transport {
  readonly kind = "webhid";
  readonly settlesWrites = false;

  constructor(public readonly device: HIDDevice) {}

  get productId(): number {
    return this.device.productId;
  }

  get productName(): string {
    return this.device.productName;
  }

  get opened(): boolean {
    return this.device.opened;
  }

  async open(): Promise<void> {
    if (!this.device.opened) {
      await this.device.open();
    }
  }

  async close(): Promise<void> {
    if (this.device.opened) {
      await this.device.close();
    }
  }

  receiveFeatureReport(reportId: number): Promise<DataView> {
    return this.device.receiveFeatureReport(reportId);
  }

  sendFeatureReport(reportId: number, data: Uint8Array<ArrayBuffer>): Promise<void> {
    return this.device.sendFeatureReport(reportId, data);
  }

  subscribeInputReports(listener: InputReportListener): () => void {
    const onInputReport = (event: HIDInputReportEvent) => listener(event.reportId, event.data);
    this.device.addEventListener("inputreport", onInputReport);
    return () => this.device.removeEventListener("inputreport", onInputReport);
  }
}
