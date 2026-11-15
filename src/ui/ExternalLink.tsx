import type { ReactNode } from "react";
import { ExternalLink as ExternalIcon } from "lucide-react";
import { openExternal } from "@/desktop/links";
import { isDesktopRuntime } from "@/desktop/runtime";
import { cx } from "./cx";

export interface ExternalLinkProps {
  href: string;
  children: ReactNode;
  className?: string;
  /** Trailing "opens outside" glyph. */
  showIcon?: boolean;
  title?: string;
}

/**
 * A link to the web. In the desktop app the system browser opens it (the
 * webview itself never navigates away); in the browser build it is a plain
 * anchor in a new tab.
 */
export function ExternalLink({ href, children, className, showIcon = false, title }: ExternalLinkProps) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      className={cx("external-link", className)}
      title={title ?? href}
      onClick={(event) => {
        if (isDesktopRuntime()) {
          event.preventDefault();
          void openExternal(href);
        }
      }}
    >
      {children}
      {showIcon ? <ExternalIcon size={12} aria-hidden="true" className="external-link-icon" /> : null}
    </a>
  );
}
