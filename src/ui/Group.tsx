import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { cx } from "./cx";

export interface GroupProps {
  title?: ReactNode;
  description?: ReactNode;
  icon?: LucideIcon;
  /** Right side of the header. */
  actions?: ReactNode;
  className?: string;
  /** Rows without the card frame's padding (setting rows bring their own). */
  flush?: boolean;
  /** No card at all: the content brings its own (editors). */
  bare?: boolean;
  id?: string;
  children: ReactNode;
}

/** A titled card. Setting rows inside are separated by hairlines. */
export function Group({
  title,
  description,
  icon: Icon,
  actions,
  className,
  flush = false,
  bare = false,
  id,
  children,
}: GroupProps) {
  return (
    <section className={cx("group", className)} aria-labelledby={title && id ? `${id}-title` : undefined} id={id}>
      {title ? (
        <header className="group-header">
          {Icon ? (
            <span className="group-icon" aria-hidden="true">
              <Icon size={16} />
            </span>
          ) : null}
          <div className="group-heading">
            <h2 id={id ? `${id}-title` : undefined}>{title}</h2>
            {description ? <p>{description}</p> : null}
          </div>
          {actions ? <div className="group-actions">{actions}</div> : null}
        </header>
      ) : null}
      {bare ? children : <div className={cx("card", flush ? "card-flush" : "card-padded")}>{children}</div>}
    </section>
  );
}
