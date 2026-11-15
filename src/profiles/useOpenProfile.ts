import { useCallback } from "react";
import { useApp } from "@/app/AppContext";
import { profileToDraft } from "./profileModel";
import { useProfiles } from "./ProfilesContext";

/**
 * Opens a profile in the Game profiles editor. An edit already in progress
 * wins: the page then shows that one rather than dropping it.
 */
export function useOpenProfile(): (id: string) => void {
  const { navigate } = useApp();
  const { config, draft, editDraft } = useProfiles();
  return useCallback(
    (id: string) => {
      if (!draft) {
        const profile = config?.profiles.find((entry) => entry.id === id);
        if (profile) {
          editDraft(profileToDraft(profile));
        }
      }
      navigate("profiles");
    },
    [config, draft, editDraft, navigate],
  );
}
