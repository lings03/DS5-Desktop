import { useCallback, useEffect, useLayoutEffect, useRef, useState, type Ref } from "react";
import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { applyTheme, readStoredTheme, resolveTheme } from "@/hooks/useTheme";
import { cx } from "@/ui/cx";
import { EVENT_FLYOUT_SHOW, desktopApi, onDesktopEvent, type FlyoutPayload } from "./api";
import { describeFlyout } from "./flyoutContent";

const VISIBLE_MS = 4_500;
const SLIDE_MS = 200;
const LANGUAGE_STORAGE_KEY = "i18nextLng";
/** Transparent margin around the card, where its shadow is drawn (px, both sides). */
const FRAME_MARGIN = 24;

/**
 * Content of the flyout notification window (`index.html?flyout`). The Rust
 * side sizes, places and shows the window once this reports its height.
 */
export function Flyout() {
  const { i18n } = useTranslation();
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

  const hide = useCallback(() => {
    clearTimers();
    setVisible(false);
    timers.current.push(window.setTimeout(() => void desktopApi.flyoutDismissed(), SLIDE_MS));
  }, []);

  const scheduleHide = useCallback(() => {
    clearTimers();
    timers.current.push(
      window.setTimeout(() => {
        if (!hovered.current) {
          hide();
        }
      }, VISIBLE_MS),
    );
  }, [hide]);

  const present = useCallback(
    (next: FlyoutPayload) => {
      // The main window may have changed language or theme since the last one.
      applyTheme(resolveTheme(readStoredTheme()));
      const language = readStorage(LANGUAGE_STORAGE_KEY);
      if (language && language !== i18n.resolvedLanguage) {
        void i18n.changeLanguage(language);
      }
      clearTimers();
      setVisible(false);
      setPayload(next);
      setSerial((value) => value + 1);
    },
    [i18n],
  );

  useEffect(() => {
    document.documentElement.classList.add("flyout-root");
    applyTheme(resolveTheme(readStoredTheme()));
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
    const height = Math.ceil(cardRef.current.getBoundingClientRect().height) + FRAME_MARGIN;
    void desktopApi.flyoutReady(height).then(() => {
      requestAnimationFrame(() => setVisible(true));
      scheduleHide();
    });
  }, [payload, serial, scheduleHide]);

  if (!payload) {
    return null;
  }

  return (
    <div className="flyout-frame">
      <FlyoutCard
        ref={cardRef}
        payload={payload}
        visible={visible}
        onClick={() => void desktopApi.flyoutClicked()}
        onClose={hide}
        onHover={(inside) => {
          hovered.current = inside;
          if (!inside) {
            scheduleHide();
          }
        }}
      />
    </div>
  );
}

export interface FlyoutCardProps {
  payload: FlyoutPayload;
  visible: boolean;
  onClick: () => void;
  onClose: () => void;
  onHover?: (inside: boolean) => void;
  ref?: Ref<HTMLDivElement>;
}

/** The notification card itself, without the window logic. */
export function FlyoutCard({ payload, visible, onClick, onClose, onHover, ref }: FlyoutCardProps) {
  const { t } = useTranslation();
  const content = describeFlyout(payload, t);
  const Icon = content.icon;
  // Battery belongs to the controller cards; a profile card is about the game.
  const showBattery =
    payload.batteryPercent !== null &&
    (payload.kind === "connected" ||
      payload.kind === "batteryLow" ||
      payload.kind === "batteryCritical" ||
      payload.kind === "chargeComplete");

  return (
    <div
      ref={ref}
      className={cx("flyout-card", visible && "is-visible", `flyout-${content.tone}`)}
      role="status"
      onClick={onClick}
      onMouseEnter={() => onHover?.(true)}
      onMouseLeave={() => onHover?.(false)}
    >
      <span className="flyout-icon" aria-hidden="true">
        <Icon size={20} />
      </span>
      <div className="flyout-body">
        <span className="flyout-app">{t("app.name")}</span>
        <strong className="flyout-title">{content.title}</strong>
        {content.detail ? <span className="flyout-detail">{content.detail}</span> : null}
        {showBattery ? (
          <span className="flyout-battery" aria-hidden="true">
            <span className="flyout-battery-fill" style={{ width: `${payload.batteryPercent}%` }} />
          </span>
        ) : null}
      </div>
      <button
        type="button"
        className="flyout-close"
        aria-label={t("common.close")}
        onClick={(event) => {
          event.stopPropagation();
          onClose();
        }}
      >
        <X size={14} aria-hidden="true" />
      </button>
    </div>
  );
}

function readStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}
