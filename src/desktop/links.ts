/** Project links. Ours first; the original project is always credited next to them. */
export const LINKS = {
  firmware: "https://github.com/lings03/DS5Dongle",
  client: "https://github.com/lings03/ds5dongle-config-web",
  upstreamFirmware: "https://github.com/awalol/DS5Dongle",
  upstreamClient: "https://github.com/awalol/ds5dongle-config-web",
  dualsenseTester: "https://github.com/daidr/dualsense-tester",
  firmwareReleases: "https://github.com/lings03/DS5Dongle/releases",
  discord: "https://discord.gg/hM4ntchGCa",
} as const;

/**
 * Opens a URL in the system browser. The desktop capability only allows
 * github.com and discord.gg; anything else is refused by the backend.
 */
export async function openExternal(url: string): Promise<void> {
  try {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } catch {
    // Opening a link is never worth an error dialog.
  }
}
