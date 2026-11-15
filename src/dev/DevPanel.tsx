import { useEffect, useReducer, useState } from "react";
import { MOCK_STORAGE_KEYS, type MockController } from "./mock";
import { PROFILE_SCENARIOS, type MockProfiles } from "./mockProfiles";
import { SCENARIOS } from "./scenarios";
import "./devpanel.css";

const PRESSES: Array<{ label: string; buttons: number[] }> = [
  { label: "✕", buttons: [9] },
  { label: "PS", buttons: [20] },
  { label: "L1+R1", buttons: [12, 13] },
  { label: "PS+↑", buttons: [20, 0] },
  { label: "L paddle", buttons: [25] },
];

/**
 * Mock controls (dev builds only). Ctrl+Shift+D hides it completely, e.g. for
 * screenshots.
 */
export function DevPanel({ controller, profiles }: { controller: MockController; profiles: MockProfiles | null }) {
  const [, refresh] = useReducer((value: number) => value + 1, 0);
  const [open, setOpen] = useState(false);
  const [hidden, setHidden] = useState(() => sessionStorage.getItem("ds5-mock-hidden") === "1");

  useEffect(() => controller.subscribe(refresh), [controller]);
  useEffect(() => profiles?.subscribePanel(refresh), [profiles]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === "d") {
        event.preventDefault();
        setHidden((value) => {
          sessionStorage.setItem("ds5-mock-hidden", value ? "0" : "1");
          return !value;
        });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  if (hidden) {
    return null;
  }

  return (
    <div className="devpanel" data-open={open || undefined}>
      <button type="button" className="devpanel-pill" onClick={() => setOpen((value) => !value)}>
        MOCK · {controller.scenario.id}
        {profiles ? ` · ${profiles.scenario.id}` : ""}
        {controller.shell === "web" ? " · web" : ""}
      </button>
      {open ? (
        <div className="devpanel-body">
          <label>
            Scenario
            <select value={controller.scenario.id} onChange={(event) => controller.setScenario(event.target.value)}>
              {SCENARIOS.map((scenario) => (
                <option key={scenario.id} value={scenario.id}>
                  {scenario.label}
                </option>
              ))}
            </select>
          </label>
          <label>
            Shell
            <select
              value={controller.shell}
              onChange={(event) => {
                localStorage.setItem(MOCK_STORAGE_KEYS.shell, event.target.value);
                window.location.reload();
              }}
            >
              <option value="desktop">desktop (auto-connect)</option>
              <option value="web">web (WebHID connect)</option>
            </select>
          </label>
          <div className="devpanel-row">
            <button type="button" onClick={() => controller.detach(false)} disabled={!controller.connected}>
              Unplug
            </button>
            <button type="button" onClick={() => controller.attach()} disabled={controller.connected}>
              Plug in
            </button>
            <button type="button" onClick={() => controller.failNextWrite()} disabled={controller.state.failNextWrite}>
              Fail next write
            </button>
          </div>
          <div className="devpanel-row">
            Press:
            {PRESSES.map((press) => (
              <button key={press.label} type="button" onClick={() => controller.press(press.buttons)}>
                {press.label}
              </button>
            ))}
          </div>
          {profiles ? (
            <>
              <label>
                Profiles
                <select value={profiles.scenario.id} onChange={(event) => profiles.setScenario(event.target.value)}>
                  {PROFILE_SCENARIOS.map((scenario) => (
                    <option key={scenario.id} value={scenario.id}>
                      {scenario.label}
                    </option>
                  ))}
                </select>
              </label>
              <div className="devpanel-row">
                <button type="button" onClick={() => profiles.toggleGame()}>
                  {profiles.running.length > 0 ? "Stop game" : "Run game"}
                </button>
                <button type="button" onClick={() => profiles.toggleForeground()}>
                  {profiles.foreground ? "Focus app" : "Focus game"}
                </button>
                <button type="button" onClick={() => profiles.setSuspended(!profiles.suspended)}>
                  {profiles.suspended ? "Unsuspend" : "Flap-trip"}
                </button>
              </div>
              <div className="devpanel-note">
                running: {profiles.running.join(", ") || "—"} · front: {profiles.foreground ?? "this app"}
              </div>
            </>
          ) : null}
          <button
            type="button"
            className="devpanel-off"
            onClick={() => {
              localStorage.removeItem(MOCK_STORAGE_KEYS.scenario);
              window.location.search = "";
            }}
          >
            Turn mock off
          </button>
        </div>
      ) : null}
    </div>
  );
}
