import { useState } from "react";
import { Pause, Play, Unplug } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useProfiles } from "@/profiles/ProfilesContext";
import { Button } from "@/ui/Button";
import { Notice } from "@/ui/Notice";
import { toast } from "@/ui/toast";

/**
 * Why profiles are (or are not) being applied right now. The most important
 * first: firmware that cannot apply them, then the flap breaker, then the
 * user's own switches, then a missing controller.
 */
export function ProfileNotices({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  const profiles = useProfiles();
  const { state, config } = profiles;
  const [busy, setBusy] = useState<"resume" | "unpause" | "enable" | null>(null);

  if (!state) {
    return null;
  }

  const run = async (kind: "resume" | "unpause" | "enable", action: () => Promise<unknown>) => {
    setBusy(kind);
    try {
      await action();
    } catch (cause) {
      toast.error(t("profiles.list.saveFailed", { message: String(cause) }), { id: "profiles-action" });
    } finally {
      setBusy(null);
    }
  };

  const notices = [];

  if (state.firmware === "unsupported") {
    notices.push(
      <Notice key="firmware" tone="warning" title={t("profiles.state.unsupportedTitle")}>
        {compact ? t("profiles.state.unsupportedShort") : t("profiles.state.unsupportedBody")}
      </Notice>,
    );
  }

  if (state.suspended === "identityFlapping" && !state.paused && state.enabled) {
    notices.push(
      <Notice
        key="suspended"
        tone="warning"
        live
        title={t("profiles.state.suspendedTitle")}
        actions={
          <Button size="sm" variant="primary" loading={busy === "resume"} onClick={() => void run("resume", profiles.resumeIdentity)}>
            {t("profiles.state.resumeSwitching")}
          </Button>
        }
      >
        {t("profiles.state.suspendedBody")}
      </Notice>,
    );
  }

  if (!compact && !state.enabled && config) {
    notices.push(
      <Notice
        key="off"
        tone="neutral"
        title={t("profiles.state.offTitle")}
        actions={
          <Button
            size="sm"
            loading={busy === "enable"}
            onClick={() =>
              void run("enable", async () => {
                const result = await profiles.save({ ...config, enabled: true });
                if (!result.ok) throw result.message;
              })
            }
          >
            {t("profiles.state.turnOn")}
          </Button>
        }
      >
        {t("profiles.state.offBody")}
      </Notice>,
    );
  } else if (!compact && state.paused) {
    notices.push(
      <Notice
        key="paused"
        tone="info"
        icon={Pause}
        title={t("profiles.state.pausedTitle")}
        actions={
          <Button size="sm" icon={Play} loading={busy === "unpause"} onClick={() => void run("unpause", () => profiles.setPaused(false))}>
            {t("profiles.state.resume")}
          </Button>
        }
      >
        {t("profiles.state.pausedBody")}
      </Notice>,
    );
  }

  if (!state.devicePresent && state.firmware !== "unsupported") {
    notices.push(
      <Notice key="device" tone="neutral" icon={Unplug} title={t("profiles.state.noDeviceTitle")}>
        {t("profiles.state.noDeviceBody")}
      </Notice>,
    );
  }

  if (notices.length === 0) {
    return null;
  }
  return <div className="notice-stack">{notices}</div>;
}
