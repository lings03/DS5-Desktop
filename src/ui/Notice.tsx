import { useEffect, useState, type ReactNode } from "react";
import { AlertTriangle, CheckCircle2, Info, OctagonAlert, X, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./Button";
import { cx } from "./cx";

export type Tone = "info" | "success" | "warning" | "danger" | "neutral";

const ICONS: Record<Tone, LucideIcon> = {
  info: Info,
  neutral: Info,
  success: CheckCircle2,
  warning: AlertTriangle,
  danger: OctagonAlert,
};

export interface NoticeProps {
  tone?: Tone;
  title?: ReactNode;
  icon?: LucideIcon;
  actions?: ReactNode;
  onDismiss?: () => void;
  className?: string;
  /** Announce changes to assistive technology. */
  live?: boolean;
  children?: ReactNode;
}

/** An inline message inside a page: never a dead end, actions sit beside it. */
export function Notice({ tone = "info", title, icon, actions, onDismiss, className, live = false, children }: NoticeProps) {
  const { t } = useTranslation();
  const Icon = icon ?? ICONS[tone];
  return (
    <div className={cx("notice", `notice-${tone}`, className)} role={live ? "status" : undefined}>
      {onDismiss && (
        <Button
          className="notice-dismiss"
          variant="subtle"
          size="sm"
          icon={X}
          iconOnly
          aria-label={t("common.dismissWarning")}
          title={t("common.dismissWarning")}
          onClick={onDismiss}
        />
      )}
      <Icon className="notice-icon" size={16} aria-hidden="true" />
      <div className="notice-body">
        {title ? <strong className="notice-title">{title}</strong> : null}
        {children ? <div className="notice-text">{children}</div> : null}
      </div>
      {actions ? <div className="notice-actions">{actions}</div> : null}
    </div>
  );
}

interface SettingWarningProps extends Pick<NoticeProps, "actions" | "live" | "children"> {
  setting: string;
  /** Pass null when the warning condition clears, even if the row stays mounted. */
  reason: string | null;
}

/** Dismiss the current condition across tabs and restarts, without changing the device. */
export function SettingWarning({ setting, reason, ...notice }: SettingWarningProps) {
  const key = `ds5bridge-dismissed-${setting}`;
  const [dismissed, setDismissed] = useState(() => {
    try {
      return window.localStorage.getItem(key);
    } catch {
      return null;
    }
  });

  useEffect(() => {
    if (dismissed === null || dismissed === reason) return;
    setDismissed(null);
    try {
      window.localStorage.removeItem(key);
    } catch {
      // Storage can be unavailable in a private browser.
    }
  }, [key, reason, dismissed]);

  if (reason === null || dismissed === reason) return null;
  const dismiss = () => {
    setDismissed(reason);
    try {
      window.localStorage.setItem(key, reason);
    } catch {
      // The current view can still dismiss the warning.
    }
  };
  return <Notice {...notice} tone="warning" className="row-notice" onDismiss={dismiss} />;
}

export function Tag({ tone = "neutral", icon: Icon, children, title }: {
  tone?: Tone;
  icon?: LucideIcon;
  title?: string;
  children: ReactNode;
}) {
  return (
    <span className={cx("tag", `tag-${tone}`)} title={title}>
      {Icon ? <Icon size={11} aria-hidden="true" /> : null}
      {children}
    </span>
  );
}
