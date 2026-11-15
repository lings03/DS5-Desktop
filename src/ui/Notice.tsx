import type { ReactNode } from "react";
import { AlertTriangle, CheckCircle2, Info, OctagonAlert, type LucideIcon } from "lucide-react";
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
  className?: string;
  /** Announce changes to assistive technology. */
  live?: boolean;
  children?: ReactNode;
}

/** An inline message inside a page: never a dead end, actions sit beside it. */
export function Notice({ tone = "info", title, icon, actions, className, live = false, children }: NoticeProps) {
  const Icon = icon ?? ICONS[tone];
  return (
    <div className={cx("notice", `notice-${tone}`, className)} role={live ? "status" : undefined}>
      <Icon className="notice-icon" size={16} aria-hidden="true" />
      <div className="notice-body">
        {title ? <strong className="notice-title">{title}</strong> : null}
        {children ? <div className="notice-text">{children}</div> : null}
      </div>
      {actions ? <div className="notice-actions">{actions}</div> : null}
    </div>
  );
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
