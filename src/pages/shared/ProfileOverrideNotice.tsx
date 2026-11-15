import { ArrowRight, Layers } from "lucide-react";
import { useTranslation } from "react-i18next";
import { overridingProfile } from "@/profiles/profileModel";
import { useProfiles } from "@/profiles/ProfilesContext";
import { useOpenProfile } from "@/profiles/useOpenProfile";
import { Button } from "@/ui/Button";
import { Notice } from "@/ui/Notice";

/**
 * On the global Buttons / Shortcuts pages: a game profile's table is what the
 * controller uses right now, so editing this page does not change what the
 * user feels in that game.
 */
export function ProfileOverrideNotice({ part }: { part: "remap" | "shortcuts" }) {
  const { t } = useTranslation();
  const { state } = useProfiles();
  const openProfile = useOpenProfile();
  const profile = overridingProfile(state, part);
  if (!profile) {
    return null;
  }
  const keys = part === "remap" ? "buttonsPage" : "shortcuts";
  return (
    <Notice
      tone="info"
      icon={Layers}
      live
      title={t(`${keys}.overrideTitle`, { name: profile.name })}
      actions={
        <Button size="sm" icon={ArrowRight} onClick={() => openProfile(profile.id)}>
          {t("buttonsPage.openProfile")}
        </Button>
      }
    >
      {t(`${keys}.overrideBody`, { name: profile.name })}
    </Notice>
  );
}
