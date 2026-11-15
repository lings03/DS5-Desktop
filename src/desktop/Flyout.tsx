import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { EVENT_FLYOUT_SHOW, desktopApi, onDesktopEvent, type FlyoutPayload } from "./api";
import { describeFlyout } from "./flyoutContent";

const VISIBLE_MS = 4_000;
const SLIDE_MS = 220;
const THEME_STORAGE_KEY = "ds5bridge-theme";
const LANGUAGE_STORAGE_KEY = "i18nextLng";

/**
 * Content of the flyout notification window (`index.html?flyout`). The Rust
 * side sizes, places and shows the window once this reports its height.
 */
export function Flyout() {
  const { t, i18n } = useTranslation();
  const [payload, setPayload] = useState<FlyoutPayload | null>(null);
  const [serial, setSerial] = useState(0);
  const [visible, setVisible] = useState(false);
  const cardRef = useRef<HTMLDivElement>(null);
  const timers = useRef<number[]>([]);
  const hovered = useRef(false);

  const clearTimers = () => {
    timers.current.forEach((id) => window.clearTimeout(id));
    timers.current = [];
  };

  const scheduleHide = useCallback(() => {
    clearTimers();
    timers.current.push(
      window.setTimeout(() => {
        if (hovered.current) {
          return;
        }
        setVisible(false);
        timers.current.push(window.setTimeout(() => void desktopApi.flyoutDismissed(), SLIDE_MS));
      }, VISIBLE_MS),
    );
  }, []);

  const present = useCallback((next: FlyoutPayload) => {
    // The main window may have changed language or theme since the last one.
    syncTheme();
    const language = readStorage(LANGUAGE_STORAGE_KEY);
    if (language && language !== i18n.resolvedLanguage) {
      void i18n.changeLanguage(language);
    }
    clearTimers();
    setVisible(false);
    setPayload(next);
    setSerial((value) => value + 1);
  }, [i18n]);

  useEffect(() => {
    document.documentElement.classList.add("flyout-root");
    syncTheme();
    const off = onDesktopEvent<FlyoutPayload>(EVENT_FLYOUT_SHOW, present);
    void desktopApi
      .flyoutPending()
      .then((pending) => pending && present(pending))
      .catch(() => undefined);
    return () => {
      off();
      clearTimers();
    };
  }, [present]);

  // Once rendered: report the size, then slide in and start the timer.
  useLayoutEffect(() => {
    if (!payload || !cardRef.current) {
      return;
    }
    const height = Math.ceil(cardRef.current.getBoundingClientRect().height) + 24;
    void desktopApi.flyoutReady(height).then(() => {
      requestAnimationFrame(() => setVisible(true));
      scheduleHide();
    });
  }, [payload, serial, scheduleHide]);

  if (!payload) {
    return null;
  }

  const content = describeFlyout(payload, t);
  const Icon = content.icon;

  return (
    <div className="flyout-frame">
      <div
        ref={cardRef}
        className={`flyout-card${visible ? " visible" : ""} ${content.tone}`}
        role="status"
        onClick={() => void desktopApi.flyoutClicked()}
        onMouseEnter={() => {
          hovered.current = true;
        }}
        onMouseLeave={() => {
          hovered.current = false;
          scheduleHide();
        }}
      >
        <div className="flyout-icon">
          <Icon size={22} aria-hidden="true" />
        </div>
        <div className="flyout-body">
          <strong className="flyout-title">{content.title}</strong>
          {content.detail && <span className="flyout-detail">{content.detail}</span>}
          {payload.batteryPercent !== null && payload.kind !== "disconnected" && (
            <div className="flyout-battery" aria-hidden="true">
              <div className="flyout-battery-fill" style={{ width: `${payload.batteryPercent}%` }} />
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function syncTheme() {
  const stored = readStorage(THEME_STORAGE_KEY);
  const dark =
    stored === "dark" || (stored !== "light" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.classList.toggle("dark", dark);
  document.documentElement.style.colorScheme = dark ? "dark" : "light";
}

function readStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}
