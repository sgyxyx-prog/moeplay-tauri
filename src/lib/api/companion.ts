// 萌游 MoeGame · 伴生工具（LE / NTLEAS / Magpie / LunaTranslator）前端 API

import { invokeCmd } from "./core";

export type LocaleLaunchMode =
  | "auto_detect"
  | "force_jp_le"
  | "force_ntleas"
  | "direct";

export interface GameCompanionProfile {
  locale_mode: LocaleLaunchMode;
  magpie_enabled: boolean;
  magpie_profile: string | null;
  luna_translator_enabled: boolean;
  pre_launch_args: string[];
  close_companions_on_exit: boolean;
}

export interface DetectedCompanionTools {
  locale_emulator: string | null;
  ntleas: string | null;
  magpie: string | null;
  luna_translator: string | null;
}

export const DEFAULT_COMPANION_PROFILE: GameCompanionProfile = {
  locale_mode: "auto_detect",
  magpie_enabled: false,
  magpie_profile: null,
  luna_translator_enabled: false,
  pre_launch_args: [],
  close_companions_on_exit: false,
};

export function detectCompanionTools(): Promise<DetectedCompanionTools> {
  return invokeCmd<DetectedCompanionTools>("detect_companion_tools");
}

export function getGameCompanionProfile(gameId: string): Promise<GameCompanionProfile> {
  return invokeCmd<GameCompanionProfile>("get_game_companion_profile", { gameId });
}

export function setGameCompanionProfile(
  gameId: string,
  profile: GameCompanionProfile,
): Promise<GameCompanionProfile> {
  return invokeCmd<GameCompanionProfile>("set_game_companion_profile", {
    gameId,
    profile,
  });
}

export function setCustomLocaleEmulatorPath(path: string | null): Promise<void> {
  return invokeCmd<void>("set_custom_le_path", { path });
}
