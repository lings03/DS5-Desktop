import type { ReactNode } from "react";
import { cx } from "./cx";

export interface PageProps {
  title: ReactNode;
  description?: ReactNode;
  /** Above the title, e.g. a link back to a list. */
  leading?: ReactNode;
  /** Right side of the header. */
  actions?: ReactNode;
  /** Pinned to the bottom of the viewport while the page scrolls (unsaved bar). */
  footer?: ReactNode;
  /** Wider content column for editors. */
  wide?: boolean;
  className?: string;
  children: ReactNode;
}

export function Page({ title, description, leading, actions, footer, wide = false, className, children }: PageProps) {
  return (
    <div className={cx("page", wide && "page-wide", className)}>
      <header className="page-header">
        <div className="page-heading">
          {leading ? <div className="page-leading">{leading}</div> : null}
          <h1 tabIndex={-1} data-page-title>
            {title}
          </h1>
          {description ? <p>{description}</p> : null}
        </div>
        {actions ? <div className="page-actions">{actions}</div> : null}
      </header>
      <div className="page-body">{children}</div>
      {footer ? <div className="page-footer">{footer}</div> : null}
    </div>
  );
}
