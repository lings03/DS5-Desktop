import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { createInstance } from "i18next";
import { I18nextProvider } from "react-i18next";
import { DeviceStrip } from "../src/components/DeviceStrip";
import { resources } from "../src/i18n/locales";
import { decodeDongleStatus } from "../src/protocol/status";

async function render(language: string, payload: number[] | null, desktop = false) {
  const i18n = createInstance();
  await i18n.init({ resources, lng: language, fallbackLng: "en" });
  const report = new Uint8Array(64);
  report[0] = 0xf9;
  if (payload) {
    report.set(payload, 1);
  }
  const html = renderToStaticMarkup(
    <I18nextProvider i18n={i18n}>
      <DeviceStrip
        authorizedDevices={[]}
        client={{}}
        deviceLabel="DualSense Edge"
        firmwareVersion="0.9.0"
        signalStrengthRssi={-60}
        audioActivity={null}
        dongleStatus={payload ? decodeDongleStatus(report) : null}
        isBusy={false}
        supported
        desktop={desktop}
        onConnect={() => undefined}
        onConnectAuthorized={() => undefined}
      />
    </I18nextProvider>,
  );
  return { html, t: i18n.t.bind(i18n) };
}

for (const language of ["en", "zh"]) {
  test(`${language}: shows battery, charging and the emulated identity`, async () => {
    // Real Edge, presented as DualSense, 60 %, charging.
    const { html, t } = await render(language, [0xc4, 0x80, 1, 0x0b, 6, 1, 0, 0, 1, 28, 1, 0]);

    expect(html).toContain("60%");
    expect(html).toContain(t("device.batteryCharging"));
    expect(html).toContain(t("device.modelDualSenseEdge"));
    expect(html).toContain(t("device.presentedAs", { model: t("device.modelDualSense") }));
  });
}

test("marks low battery and hides the identity note when not emulated", async () => {
  const { html, t } = await render("en", [0xc4, 0x80, 1, 0x01, 1, 0, 0, 0xff, 0, 0, 0, 0]);

  expect(html).toContain("device-battery low");
  expect(html).toContain("10%");
  expect(html).not.toContain(t("device.presentedAs", { model: t("device.modelDualSense") }));
});

test("older firmware without extended status shows no battery", async () => {
  const { html } = await render("en", null);

  expect(html).not.toContain("device-battery");
});

test("desktop hides the WebHID connect buttons", async () => {
  const web = await render("en", null);
  const desktop = await render("en", null, true);

  expect(web.html).toContain(web.t("device.connect"));
  expect(desktop.html).not.toContain(desktop.t("device.connect"));
});
