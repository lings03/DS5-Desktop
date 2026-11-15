import { useId, useState, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";
import { useTranslation } from "react-i18next";
import { cx } from "./cx";

export interface SettingRowIds {
  labelId: string;
  descriptionId: string;
}

export interface SettingRowProps {
  label: ReactNode;
  /** One short line, always visible. */
  description?: ReactNode;
  /** Longer explanation behind a "Learn more" disclosure. */
  details?: ReactNode;
  /** Small tags after the label, e.g. "Needs USB reconnect". */
  tags?: ReactNode;
  /** The control; receives ids to label itself with. */
  control: (ids: SettingRowIds) => ReactNode;
  /** "inline": control on the right. "stacked": control under the text, full width. */
  layout?: "inline" | "stacked";
  /** The value differs from what the device holds. */
  changed?: boolean;
  disabled?: boolean;
  /** Extra content under the row (inline notices). */
  children?: ReactNode;
}

export function SettingRow({
  label,
  description,
  details,
  tags,
  control,
  layout = "inline",
  changed = false,
  disabled = false,
  children,
}: SettingRowProps) {
  const { t } = useTranslation();
  const id = useId();
  const ids: SettingRowIds = { labelId: `${id}-label`, descriptionId: `${id}-description` };
  const [open, setOpen] = useState(false);

  return (
    <div className={cx("setting-row", `setting-row-${layout}`, changed && "is-changed", disabled && "is-disabled")}>
      <div className="setting-row-main">
        <div className="setting-row-text">
          <div className="setting-row-title">
            <span id={ids.labelId} className="setting-row-label">
              {label}
            </span>
            {changed ? (
              <span className="changed-dot" title={t("staged.changedField")}>
                <span className="visually-hidden">{t("staged.changedField")}</span>
              </span>
            ) : null}
            {tags}
          </div>
          {description || details ? (
            <div id={ids.descriptionId} className="setting-row-description">
              {description}
              {details ? (
                <button
                  type="button"
                  className={cx("disclosure", open && "is-open")}
                  aria-expanded={open}
                  aria-controls={`${id}-details`}
                  onClick={() => setOpen((value) => !value)}
                >
                  {open ? t("common.showLess") : t("common.learnMore")}
                  <ChevronDown size={12} aria-hidden="true" />
                </button>
              ) : null}
            </div>
          ) : null}
        </div>
        <div className="setting-row-control">{control(ids)}</div>
      </div>
      {details && open ? (
        <div id={`${id}-details`} className="setting-row-details">
          {details}
        </div>
      ) : null}
      {children}
    </div>
  );
}
