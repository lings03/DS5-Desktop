import { Usb } from "lucide-react";
import { Trans, useTranslation } from "react-i18next";
import { ControllerArtwork } from "@/components/ControllerArtwork";
import { useDevice } from "@/device/DeviceContext";
import { Button } from "@/ui/Button";
import { Notice } from "@/ui/Notice";

const GESTURES = ["click", "double", "triple", "long"] as const;

/** What to do when there is no controller: the disconnected home screen. */
export function ConnectGuide() {
  const { t } = useTranslation();
  const device = useDevice();
  const web = device.shell === "web";
  const unsupported = device.phase === "unsupported";

  return (
    <div className="page">
      <section className="connect-hero card">
        <div className="connect-hero-art">
          <ControllerArtwork model="dualsense" className="artwork-static artwork-dim" />
        </div>
        <div className="connect-hero-text">
          {!web ? (
            <p className="eyebrow eyebrow-live">
              <span className="pulse-dot" aria-hidden="true" />
              {t("status.waiting")}
            </p>
          ) : null}
          <h1 tabIndex={-1} data-page-title>
            {t(web ? "connect.titleWeb" : "connect.title")}
          </h1>
          <p className="connect-lead">{t(web ? "connect.leadWeb" : "connect.lead")}</p>
          {web && !unsupported ? (
            <div className="connect-actions">
              <Button variant="primary" icon={Usb} onClick={() => void device.connect()}>
                {t("status.connect")}
              </Button>
              <span className="connect-actions-hint">{t("connect.pickerHint")}</span>
            </div>
          ) : null}
        </div>
      </section>

      {unsupported ? (
        <Notice tone="warning" title={t("status.unsupportedTitle")}>
          {t("connect.unsupported")}
        </Notice>
      ) : null}

      <div className="connect-columns">
        <section className="card connect-steps" aria-labelledby="connect-steps-title">
          <h2 id="connect-steps-title" className="info-card-title">
            {t("connect.stepsTitle")}
          </h2>
          <ol className="steps">
            <li>
              <strong>{t("connect.step1Title")}</strong>
              <span>{t("connect.step1")}</span>
            </li>
            <li>
              <strong>{t("connect.step2Title")}</strong>
              <span>{t("connect.step2")}</span>
            </li>
            <li>
              <strong>{t("connect.step3Title")}</strong>
              <span>
                <Trans i18nKey="connect.step3" components={{ key: <kbd className="key" /> }} />
              </span>
              <span>
                <Trans i18nKey="connect.slotPairing" components={{ key: <kbd className="key" /> }} />
              </span>
            </li>
          </ol>
        </section>

        <section className="card connect-gestures" aria-labelledby="connect-gestures-title">
          <h2 id="connect-gestures-title" className="info-card-title">
            {t("connect.gesturesTitle")}
          </h2>
          <p className="card-lead">{t("connect.gesturesLead")}</p>
          <dl className="gesture-list">
            {GESTURES.map((gesture) => (
              <div key={gesture} className="gesture-row">
                <dt>{t(`connect.gesture.${gesture}`)}</dt>
                <dd>{t(`connect.gesture.${gesture}Effect`)}</dd>
              </div>
            ))}
          </dl>
        </section>
      </div>
    </div>
  );
}
