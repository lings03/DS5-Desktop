import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ControllerModel } from "@/protocol/ds5BridgeHid";
import type { DonglePairings } from "@/protocol/status";
import type { ControllerIdentity } from "./identity";

const STORAGE = "ds5bridge-controller-names-v1";

export function mac(address: number[]) {
  return address.map((byte) => byte.toString(16).padStart(2, "0")).join(":").toUpperCase();
}

export const COLORS = [
  "white", "black", "green", "blue", "red", "pink", "purple", "silver", "camo", "teal", "indigo", "pearl",
  "gold", "yellow", "orange", "grey",
] as const;
export type ColorChoice = "auto" | "none" | typeof COLORS[number];

// Factory codes, independent of the current light-bar RGB. References:
// github.com/dualshock-tools/dualshock-tools.github.io/blob/main/js/controllers/ds5-controller.js
// github.com/daidr/dualsense-tester/blob/main/src/utils/dualsense/ds.type.ts
const factoryColors: Record<string, string> = {
  "00": "white", "01": "black", "02": "red", "03": "pink", "04": "purple", "05": "blue",
  "06": "camo", "07": "volcanicRed", "08": "silver", "09": "cobaltBlue", "10": "teal",
  "11": "indigo", "12": "pearl", "13": "technoRed", "14": "green", "15": "rhythmBlue", "30": "anniversary",
};
const editions: Record<string, string> = {
  Z1: "God of War Ragnarök", Z2: "Spider-Man 2", Z3: "Astro Bot", Z4: "Fortnite",
  Z5: "Monster Hunter Wilds", Z6: "The Last of Us", Z7: "Ghost of Yōtei Gold", Z8: "Ghost of Yōtei Black",
  ZA: "God of War 20th Anniversary", ZB: "Icon Blue", ZC: "Astro Bot Joyful", ZD: "Marathon",
  ZE: "Genshin Impact", ZF: "007 First Light", ZH: "GTA VI Black", ZI: "GTA VI White",
  ZJ: "Wolverine Battle Yellow", ZK: "Wolverine Adamantium", ZM: "Gran Turismo",
};

interface ControllerRecord {
  model?: ControllerModel;
  code?: string;
  nickname?: string;
  color?: ColorChoice;
}
type Directory = Record<string, ControllerRecord>;

function load(): Directory {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE) ?? "{}");
    return saved && typeof saved === "object" && !Array.isArray(saved) ? saved : {};
  } catch {
    return {};
  }
}

function persist(directory: Directory) {
  try {
    localStorage.setItem(STORAGE, JSON.stringify(directory));
    return true;
  } catch {
    return false;
  }
}

/** Mounted for the whole device session so even a visit to Overview teaches the pairing list. */
export function useControllerNames(list: DonglePairings | null | undefined, identity: ControllerIdentity | null) {
  const { t } = useTranslation();
  const [directory, setDirectory] = useState(load);
  const active = list?.active ? mac(list.active) : null;
  const model = identity?.confirmed ? identity.real : null;
  const code = list?.colorCode;

  useEffect(() => {
    if (!active || !model) return;
    const old = directory[active];
    const detected = code ?? old?.code;
    if (old?.model === model && old.code === detected) return;
    const next = { ...directory, [active]: { ...old, model, code: detected } };
    setDirectory(next);
    persist(next);
  }, [active, model, code, directory]);

  function get(id: string) {
    const stored = directory[id];
    const physical = (id === active && model) || stored?.model;
    const modelName = physical === "dualsense-edge" ? t("device.modelDualSenseEdge")
      : physical === "dualsense" ? "DualSense 5" : t("pairings.controller");
    const detected = (id === active ? code : null) ?? stored?.code;
    const key = detected && factoryColors[detected];
    const automatic = key ? t(`pairings.colors.${key}`) : (detected && editions[detected]) || "";
    const color = stored?.color ?? "auto";
    const nickname = stored?.nickname ?? "";
    const defaultName = (choice: ColorChoice) => {
      const suffix = choice === "auto" ? automatic : choice === "none" ? "" : t(`pairings.colors.${choice}`);
      return suffix ? `${modelName} ${suffix}` : modelName;
    };
    return { nickname, color, automatic, defaultName, title: nickname || defaultName(color) };
  }

  function save(id: string, nickname: string, color: ColorChoice) {
    const next = { ...directory, [id]: { ...directory[id], nickname: nickname.trim(), color } };
    if (!persist(next)) return false;
    setDirectory(next);
    return true;
  }

  return { get, save, activeName: active && model ? get(active).title : null };
}
