import { useRef, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { useDevice, useDrafts } from "@/device/DeviceContext";
import { LINKS } from "@/desktop/links";
import { useUpdates } from "@/desktop/Updates";
import { useProfiles } from "@/profiles/ProfilesContext";
import { ExternalLink } from "@/ui/ExternalLink";
import { cx } from "@/ui/cx";
import { NAV_APP, NAV_MAIN, hrefFor, type NavItem, type Route } from "./routes";
import { SidebarStatus } from "./SidebarStatus";

export function Sidebar({ route, onNavigate }: { route: Route; onNavigate: (route: Route) => void }) {
  const { t } = useTranslation();
  const drafts = useDrafts();
  const { shell } = useDevice();
  const updates = useUpdates();
  const profiles = useProfiles();
  const listRef = useRef<HTMLElement>(null);

  const unsaved: Partial<Record<Route, number>> = {
    buttons: drafts.remap.changed.length,
    shortcuts: drafts.shortcuts.changed.length,
    dongle: drafts.config.changed.length,
    profiles: profiles.draftDirty ? 1 : 0,
  };

  // Up/Down walk the navigation like a list box; Tab still leaves it.
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") {
      return;
    }
    const links = Array.from(listRef.current?.querySelectorAll<HTMLAnchorElement>("a.nav-item") ?? []);
    const index = links.indexOf(document.activeElement as HTMLAnchorElement);
    if (index < 0) {
      return;
    }
    event.preventDefault();
    links[(index + (event.key === "ArrowDown" ? 1 : -1) + links.length) % links.length]?.focus();
  };

  const renderItem = ({ route: target, icon: Icon, label }: NavItem) => {
    if (target === "firmware" && !updates) return null;
    if (target === "pairings" && shell !== "desktop") return null;
    const count = unsaved[target] ?? 0;
    const active = route === target;
    return (
      <li key={target}>
        <a
          href={hrefFor(target)}
          className={cx("nav-item", active && "is-active")}
          aria-current={active ? "page" : undefined}
          onClick={(event) => {
            event.preventDefault();
            onNavigate(target);
          }}
        >
          <Icon size={18} aria-hidden="true" className="nav-icon" />
          <span className="nav-label">{t(label)}</span>
          {target === "settings" && updates?.desktop?.available && (
            <span className="mini-badge">{t("updates.desktop.newVersion")}</span>
          )}
          {count > 0 ? (
            <span className="nav-badge" title={t("staged.unsavedCount", { count })}>
              <span className="visually-hidden">{t("staged.unsavedCount", { count })}</span>
            </span>
          ) : null}
        </a>
      </li>
    );
  };

  return (
    <aside className="sidebar" data-tauri-drag-region>
      <div className="sidebar-brand" data-tauri-drag-region="deep">
        <img src="/pwa-icon-small.svg" alt="" width={24} height={24} draggable={false} />
        <span className="sidebar-brand-name">{t("app.name")}</span>
      </div>
      <nav className="sidebar-nav" aria-label={t("nav.label")} ref={listRef} onKeyDown={onKeyDown}>
        <ul className="nav-list">{NAV_MAIN.map(renderItem)}</ul>
        <hr className="nav-divider" />
        <ul className="nav-list">{NAV_APP.map(renderItem)}</ul>
      </nav>
      <div className="sidebar-bottom">
        <SidebarStatus onOpen={() => onNavigate("overview")} />
        <p className="sidebar-credit">
          {t("about.basedOn")}{" "}
          <ExternalLink href={LINKS.upstreamFirmware} className="sidebar-credit-link">
            awalol/DS5Dongle
          </ExternalLink>
        </p>
      </div>
    </aside>
  );
}
