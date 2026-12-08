export { registerBuiltinExtensions } from "./builtin-contributions";
export {
  ExtensionHostProvider,
  ExtensionSlot,
  useExtActive,
  useExtOwnSetting,
  useExtSetting,
  useExtensionHost,
  useExtensionService,
} from "./context";
export {
  getActiveSlotContributions,
  registerSlotContribution,
  unregisterSlotContribution,
} from "./registry";
export {
  isExtensionActive,
  readExtensionSettingSnapshot,
  readPublicExtensionSetting,
} from "./settings-bridge";
export type {
  ExtensionHostContext,
  ExtensionServiceMap,
  ExtensionServiceName,
  ExtensionSettingsSnapshot,
  ExtensionSlotContribution,
  ExtensionSlotMap,
  ExtensionSlotName,
} from "./types";
