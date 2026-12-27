import { Tag } from "@/ui/Notice";
import type { ReleaseNotes } from "./releaseNotes";

export function ReleaseNotesList({ releases }: { releases: ReleaseNotes[] }) {
  return (
    <div className="release-notes selectable">
      {releases.map(({ version, items }) => (
        <section key={version}>
          <h3 className="mono">{version.startsWith("v") ? version : `v${version}`}</h3>
          <ul>
            {items.map(({ label, text }, i) => (
              <li key={i}><Tag>{label}</Tag><span>{text}</span></li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
