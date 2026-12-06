export type StartAppItem = {
  id: string;
  name: string;
  icon: string;
  category?: string;
  folderChildren?: StartAppItem[];
};

export type StartCategory = {
  id: string;
  name: string;
  items: StartAppItem[];
};

export type StartRecommendedItem = {
  id: string;
  name: string;
  detail: string;
  icon: string;
};

function svg(body: string): string {
  return `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">${body}</svg>`,
  )}`;
}

const ICONS = {
  // Row 1
  eoBox: svg(
    `<rect x="6" y="6" width="36" height="36" rx="9" fill="#5B4AE6"/><path d="M15 24c0-5 4-9 9-9s9 4 9 9-4 9-9 9-9-4-9-9Z" fill="none" stroke="#fff" stroke-width="3"/><circle cx="24" cy="24" r="3.5" fill="#7BE3FF"/>`,
  ),
  displayTool: svg(
    `<rect x="6" y="9" width="36" height="24" rx="4" fill="#39B8FF"/><rect x="10" y="13" width="28" height="16" rx="2" fill="#0F3457"/><rect x="20" y="34" width="8" height="4" fill="#9BB5CE"/><rect x="14" y="38" width="20" height="3" rx="1.5" fill="#9BB5CE"/>`,
  ),
  foxNet: svg(
    `<rect x="6" y="6" width="36" height="36" rx="9" fill="#2A2156"/><path d="M12 16l6 7h12l6-7-2 16-10 6-10-6-2-16Z" fill="#6E59F7"/><path d="M18 23l6 4 6-4-6 11-6-11Z" fill="#A5B4FC"/>`,
  ),
  rubik: svg(
    `<rect x="8" y="8" width="14" height="14" rx="2" fill="#EF4444"/><rect x="26" y="8" width="14" height="14" rx="2" fill="#3B82F6"/><rect x="8" y="26" width="14" height="14" rx="2" fill="#FACC15"/><rect x="26" y="26" width="14" height="14" rx="2" fill="#22C55E"/>`,
  ),
  blender: svg(
    `<circle cx="25" cy="27" r="11" fill="none" stroke="#F5792A" stroke-width="5"/><circle cx="25" cy="27" r="4.5" fill="#2B77C7"/><path d="M23 16 11 22M20 14l9-5M15 28l-6 7" stroke="#F5792A" stroke-width="4.5" stroke-linecap="round"/>`,
  ),
  doc3d: svg(
    `<path d="M12 6h16l10 10v26a2 2 0 0 1-2 2H12a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z" fill="#F3F4F6"/><path d="M28 6v10h10Z" fill="#CBD5E1"/><path d="M17 26h14M17 32h10" stroke="#94A3B8" stroke-width="2.5" stroke-linecap="round"/>`,
  ),
  calc: svg(
    `<rect x="10" y="6" width="28" height="36" rx="5" fill="#3D4C5C"/><rect x="14" y="10" width="20" height="7" rx="2" fill="#9BB6CE"/><rect x="14" y="20" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="21.5" y="20" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="29" y="20" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="14" y="26" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="21.5" y="26" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="29" y="26" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="14" y="32" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="21.5" y="32" width="5" height="4" rx="1" fill="#CBD5E1"/><rect x="29" y="32" width="5" height="6" rx="1.5" fill="#4BB4F6"/>`,
  ),
  nekobox: svg(
    `<path d="M10 25h28l-3 15H13l-3-15Z" fill="#B98756"/><path d="M8 25l6-5h20l6 5H8Z" fill="#CFA06E"/><circle cx="24" cy="17" r="7.5" fill="#FFE4D6"/><path d="M16 18c0-6 3.5-10 8-10s8 4 8 10c-2-3-4-4-8-4s-6 1-8 4Z" fill="#79C7F2"/><path d="M16 11l3-4 2 4M27 11l2-4 3 4" fill="#79C7F2"/><circle cx="21.5" cy="17.5" r="1" fill="#2A2A35"/><circle cx="26.5" cy="17.5" r="1" fill="#2A2A35"/>`,
  ),
  steam: svg(
    `<defs><linearGradient id="st" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#14325B"/><stop offset="1" stop-color="#226CA8"/></linearGradient></defs><circle cx="24" cy="24" r="19" fill="url(#st)"/><circle cx="30" cy="19" r="5.5" fill="none" stroke="#fff" stroke-width="3"/><circle cx="19" cy="30" r="4" fill="none" stroke="#fff" stroke-width="2.5"/><path d="M9 24l9.5 4.2M26 22l-5.5 6" stroke="#fff" stroke-width="4" stroke-linecap="round"/>`,
  ),
  chrome: svg(
    `<circle cx="24" cy="24" r="18" fill="#FBBC05"/><path d="M24 6a18 18 0 0 1 15.6 9H24l-6 10.4L8.4 15A18 18 0 0 1 24 6Z" fill="#EA4335"/><path d="M8.4 15 18 31.6 24 42A18 18 0 0 1 8.4 15Z" fill="#34A853"/><circle cx="24" cy="24" r="8.5" fill="#fff"/><circle cx="24" cy="24" r="6.5" fill="#1A73E8"/>`,
  ),
  // Row 2
  vscode: svg(
    `<path d="M34 6 19 20l-9-7-4 2.5v17l4 2.5 9-7L34 42l8-4V10l-8-4Zm0 9.5v17L24 24l10-8.5Z" fill="#2196F3"/><path d="M34 6v36l8-4V10l-8-4Z" fill="#007ACC"/>`,
  ),
  gearup: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#0B1120"/><path d="M13 24 31 11l-4 13 4 13L13 24Z" fill="none" stroke="#38BDF8" stroke-width="3.2" stroke-linejoin="round"/><path d="M20 24l10-6-2 6 2 6-10-6Z" fill="#818CF8"/>`,
  ),
  cursor: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#19191B"/><path d="M24 10 36 17v14l-12 7-12-7V17l12-7Z" fill="#3F3F46"/><path d="M24 10 36 17 24 24 12 17l12-7Z" fill="#FAFAFA"/><path d="M24 24v14l12-7V17l-12 7Z" fill="#A1A1AA"/>`,
  ),
  folder: svg(
    `<path d="M6 12a3 3 0 0 1 3-3h10l4 4h16a3 3 0 0 1 3 3v20a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3V12Z" fill="#E3A924"/><path d="M6 17h36v19a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3V17Z" fill="#F9CD54"/>`,
  ),
  obs: svg(
    `<circle cx="24" cy="24" r="19" fill="#18181B" stroke="#D4D4D8" stroke-width="2"/><path d="M24 11a7 7 0 0 1 6 10.5A7 7 0 0 1 20 31a7 7 0 0 1-2.5-12.5A7 7 0 0 1 24 11Z" fill="none" stroke="#F4F4F5" stroke-width="2.6"/><circle cx="24" cy="19" r="3" fill="#F4F4F5"/><circle cx="19" cy="27" r="3" fill="#F4F4F5"/><circle cx="29" cy="27" r="3" fill="#F4F4F5"/>`,
  ),
  outlook: svg(
    `<rect x="17" y="13" width="23" height="23" rx="2.5" fill="#E2E8F0"/><path d="M17 17l11.5 8L40 17" fill="none" stroke="#0284C7" stroke-width="2.4"/><rect x="7" y="10" width="20" height="28" rx="3" fill="#0369A1"/><circle cx="17" cy="24" r="5.5" fill="none" stroke="#fff" stroke-width="2.6"/>`,
  ),
  // Row 3
  lmStudio: svg(
    `<defs><linearGradient id="lm" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#6D28D9"/><stop offset="1" stop-color="#4338CA"/></linearGradient></defs><rect x="5" y="5" width="38" height="38" rx="9" fill="url(#lm)"/><rect x="12" y="13" width="18" height="3.2" rx="1.6" fill="#E0E7FF"/><rect x="15" y="19" width="22" height="3.2" rx="1.6" fill="#fff"/><rect x="11" y="25" width="20" height="3.2" rx="1.6" fill="#C7D2FE"/><rect x="16" y="31" width="18" height="3.2" rx="1.6" fill="#A5B4FC"/>`,
  ),
  bambu: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#00AE42"/><path d="M17 11h5.5v13L17 26.5V11ZM25.5 11H31v10.5l-5.5 2.5V11ZM17 29.5l5.5-2.5V37H17v-7.5ZM25.5 27l5.5-2.5V37h-5.5V27Z" fill="#fff"/>`,
  ),
  v2rayN: svg(
    `<defs><linearGradient id="vn" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#38BDF8"/><stop offset="1" stop-color="#0284C7"/></linearGradient></defs><circle cx="24" cy="24" r="19" fill="url(#vn)"/><path d="M13 15h6l5 14 7-14h4.5L26 36h-4.5L13 15Z" fill="#fff"/>`,
  ),
  v2RayTun: svg(
    `<circle cx="24" cy="24" r="19" fill="#050507" stroke="#27272A" stroke-width="1.5"/><text x="24" y="29" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="14" font-weight="800" fill="#fff">V2</text>`,
  ),
  powertoys: svg(
    `<rect x="6" y="8" width="36" height="32" rx="4" fill="#D6D3D1"/><rect x="9" y="12" width="30" height="24" rx="2" fill="#292524"/><rect x="11" y="14" width="5.5" height="20" rx="1" fill="#EF4444"/><rect x="18" y="14" width="5.5" height="20" rx="1" fill="#FACC15"/><rect x="24.5" y="14" width="5.5" height="20" rx="1" fill="#22C55E"/><rect x="31.5" y="14" width="5.5" height="20" rx="1" fill="#3B82F6"/>`,
  ),
  chatgpt: svg(
    `<path d="M24 8a6.5 6.5 0 0 1 6 4 6.5 6.5 0 0 1 6 6.5 6.5 6.5 0 0 1-1 9.5 6.5 6.5 0 0 1-6.5 6.5 6.5 6.5 0 0 1-9-1 6.5 6.5 0 0 1-6.5-6.5 6.5 6.5 0 0 1 1-9.5A6.5 6.5 0 0 1 24 8Z" fill="none" stroke="#F4F4F5" stroke-width="2.6"/><circle cx="24" cy="24" r="4.5" fill="none" stroke="#F4F4F5" stroke-width="2.4"/>`,
  ),
  // Row 4
  whatsapp: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#25D366"/><path d="M24 12a11.5 11.5 0 0 0-9.9 17.3L12.5 36l6.9-1.8A11.5 11.5 0 1 0 24 12Z" fill="none" stroke="#fff" stroke-width="2.8"/><path d="M20 19.5c.6-.7 1.4-.4 1.8.4l.7 1.6c.2.5 0 1-.4 1.3l-.6.5c.7 1.3 1.8 2.3 3.1 3l.5-.6c.4-.4.9-.5 1.4-.3l1.6.7c.7.4 1 1.2.4 1.8-.9 1-2.5 1.3-4.1.6-2.8-1.2-5.1-3.6-6.3-6.4-.6-1.4-.2-2.9.9-3.6Z" fill="#fff"/>`,
  ),
  sota: svg(
    `<ellipse cx="24" cy="27" rx="6" ry="9" fill="#FACC15"/><path d="M18 24h12M19 29h10" stroke="#18181B" stroke-width="2.4"/><path d="M17 19c-4-4-8-2-6 3s7 3 7 3M31 19c4-4 8-2 6 3s-7 3-7 3" fill="#FDE047"/>`,
  ),
  epic: svg(
    `<path d="M10 7h28v25l-14 9-14-9V7Z" fill="#27272A" stroke="#E4E4E7" stroke-width="2"/><text x="24" y="21" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="8.5" font-weight="800" fill="#fff">EPIC</text><text x="24" y="29" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="6" font-weight="700" fill="#D4D4D8">GAMES</text>`,
  ),
  comfy: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#1F2229"/><path d="M31 15H20a6 6 0 0 0-6 6v6a6 6 0 0 0 6 6h11v-6H21v-6h10v-6Z" fill="#FACC15"/>`,
  ),
  solidcraft: svg(
    `<path d="M24 8 38 16v9l-14 8-14-8v-9l14-8Z" fill="#2563EB"/><path d="M24 8 38 16 24 24 10 16l14-8Z" fill="#60A5FA"/><path d="M10 24 24 32v9L10 33v-9Z" fill="#1D4ED8"/>`,
  ),
  screenLingo: svg(
    `<defs><linearGradient id="sl" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#38BDF8"/><stop offset="1" stop-color="#8B5CF6"/></linearGradient></defs><rect x="5" y="5" width="38" height="38" rx="9" fill="url(#sl)"/><text x="19" y="25" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="16" font-weight="800" fill="#fff">A</text><path d="M22 30h12m0 0-4-4m4 4-4 4" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>`,
  ),
  // Row 5 + Categories
  antigravity: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#18181C"/><path d="M24 11 35 35h-5.2l-2.4-5.5h-6.8L18.2 35H13L24 11Zm0 10-2.2 5h4.4L24 21Z" fill="#E4E4E7"/>`,
  ),
  incy: svg(
    `<rect x="5" y="5" width="38" height="38" rx="9" fill="#111C12"/><circle cx="24" cy="24" r="10" fill="none" stroke="#84CC16" stroke-width="4.5" stroke-dasharray="44 20"/>`,
  ),
  yandex: svg(
    `<circle cx="24" cy="24" r="19" fill="#FFFFFF"/><path d="M26 37V25.5L33 11h-4.8L24 20.6 19.8 11H15l7 14.5V37h4Z" fill="#FC3F1D"/>`,
  ),
  arc: svg(
    `<rect x="6" y="6" width="36" height="36" rx="10" fill="#EFF6FF"/><path d="M24 12 34 34h-5l-5-11-5 11h-5l10-22Z" fill="#3B82F6"/><path d="M18 28h12" stroke="#F43F5E" stroke-width="3" stroke-linecap="round"/>`,
  ),
  telegram: svg(
    `<circle cx="24" cy="24" r="19" fill="#2AABEE"/><path d="M11.5 23.6 33.4 15c1-.4 1.9.2 1.6 1.7l-3.7 17.5c-.3 1.2-1 1.5-2 .9l-5.6-4.1-2.7 2.6c-.3.3-.6.6-1.2.6l.4-5.7 10.4-9.4c.5-.4-.1-.6-.7-.2l-12.8 8-5.5-1.7c-1.2-.4-1.2-1.2.3-1.6Z" fill="#fff"/>`,
  ),
  explorer: svg(
    `<path d="M6 12a3 3 0 0 1 3-3h10l4 4h16a3 3 0 0 1 3 3v20a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3V12Z" fill="#E3A924"/><path d="M6 18h36v18a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3V18Z" fill="#F9CD54"/><rect x="18" y="29" width="12" height="6" rx="1.5" fill="#2563EB"/>`,
  ),
  settingsDevice: svg(
    `<rect x="12" y="9" width="26" height="20" rx="3" fill="#0284C7"/><rect x="16" y="13" width="18" height="12" rx="1.5" fill="#38BDF8"/><rect x="20" y="31" width="10" height="3" fill="#7DD3FC"/><rect x="8" y="18" width="11" height="20" rx="2.5" fill="#3B82F6"/>`,
  ),
  notepad: svg(
    `<rect x="11" y="9" width="26" height="31" rx="3.5" fill="#7DD3FC"/><rect x="11" y="9" width="26" height="6" rx="2" fill="#0284C7"/><path d="M16 21h16M16 26h16M16 31h11" stroke="#0369A1" stroke-width="2.4" stroke-linecap="round"/>`,
  ),
  edge: svg(
    `<circle cx="24" cy="24" r="18" fill="#0EA5E9"/><path d="M12 24a12 12 0 0 1 22-6c-4-2-9-1-11 3 3 0 6 2 6 6a7 7 0 0 1-14 2c-2-1-3-3-3-5Z" fill="#34D399"/>`,
  ),
  office: svg(
    `<rect x="7" y="7" width="15" height="15" rx="3" fill="#16A34A"/><rect x="26" y="7" width="15" height="15" rx="3" fill="#2563EB"/><rect x="7" y="26" width="15" height="15" rx="3" fill="#0EA5E9"/><rect x="26" y="26" width="15" height="15" rx="3" fill="#F97316"/>`,
  ),
  clipchamp: svg(
    `<rect x="7" y="9" width="34" height="12" rx="6" fill="#A855F7"/><rect x="11" y="19" width="26" height="10" rx="5" fill="#7E22CE"/><rect x="7" y="27" width="34" height="12" rx="6" fill="#C084FC"/>`,
  ),
  terminal: svg(
    `<rect x="6" y="9" width="36" height="30" rx="5" fill="#27272A" stroke="#52525B" stroke-width="2"/><path d="M14 20l6 4-6 4M23 28h10" fill="none" stroke="#E4E4E7" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>`,
  ),
  mediaPlayer: svg(
    `<defs><linearGradient id="mp" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#F97316"/><stop offset="1" stop-color="#EC4899"/></linearGradient></defs><circle cx="24" cy="24" r="18" fill="#27272A" stroke="url(#mp)" stroke-width="4"/><path d="M20 17l12 7-12 7V17Z" fill="#fff"/>`,
  ),
  ea: svg(
    `<circle cx="24" cy="24" r="18" fill="#18181B" stroke="#F4F4F5" stroke-width="2"/><text x="24" y="29" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="14" font-weight="900" font-style="italic" fill="#fff">EA</text>`,
  ),
  git: svg(
    `<rect x="6" y="6" width="36" height="36" rx="9" fill="#F05032"/><circle cx="19" cy="18" r="3" fill="#fff"/><circle cx="29" cy="24" r="3" fill="#fff"/><circle cx="19" cy="31" r="3" fill="#fff"/><path d="M19 21v7M19 18l10 6" stroke="#fff" stroke-width="2.5"/>`,
  ),
  lumen: svg(
    `<rect x="6" y="6" width="36" height="36" rx="10" fill="#141416" stroke="#D5DDD0" stroke-width="2"/><circle cx="24" cy="24" r="8" fill="#D5DDD0"/>`,
  ),
  spotify: svg(
    `<circle cx="24" cy="24" r="18" fill="#1DB954"/><path d="M15 19c6-1.8 13-1.4 18 1.4M16.5 24.5c5-1.4 10.8-1.1 15 1.2M18 29.8c4-1 8.6-.8 12 .9" fill="none" stroke="#111" stroke-width="2.6" stroke-linecap="round"/>`,
  ),
  discord: svg(
    `<rect x="6" y="8" width="36" height="32" rx="9" fill="#5865F2"/><circle cx="19" cy="24" r="3" fill="#fff"/><circle cx="29" cy="24" r="3" fill="#fff"/>`,
  ),
};

export const PINNED_ITEMS: StartAppItem[] = [
  {
    id: "folder-system",
    name: "система",
    icon: ICONS.eoBox,
    folderChildren: [
      { id: "sys-eo", name: "Equalizer APO", icon: ICONS.eoBox },
      { id: "sys-disp", name: "Монитор", icon: ICONS.displayTool },
      { id: "sys-clash", name: "Mihomo Party", icon: ICONS.foxNet },
      { id: "sys-cube", name: "Color Tools", icon: ICONS.rubik },
    ],
  },
  {
    id: "folder-3d",
    name: "3D",
    icon: ICONS.blender,
    folderChildren: [
      { id: "3d-blender", name: "Blender", icon: ICONS.blender },
      { id: "3d-doc", name: "3D Viewer", icon: ICONS.doc3d },
    ],
  },
  { id: "calc", name: "Калькулятор", icon: ICONS.calc },
  { id: "nekobox", name: "nekobox.exe", icon: ICONS.nekobox },
  { id: "steam", name: "Steam", icon: ICONS.steam },
  { id: "chrome", name: "Google Chrome", icon: ICONS.chrome },

  { id: "vscode", name: "VS Code", icon: ICONS.vscode },
  { id: "gearup", name: "GearUP", icon: ICONS.gearup },
  { id: "cursor", name: "Cursor", icon: ICONS.cursor },
  { id: "mk", name: "mk", icon: ICONS.folder },
  { id: "obs", name: "OBS Studio (64bit)", icon: ICONS.obs },
  { id: "outlook", name: "Outlook 2016", icon: ICONS.outlook },

  { id: "lm-studio", name: "LM Studio", icon: ICONS.lmStudio },
  { id: "bambu", name: "Bambu Studio", icon: ICONS.bambu },
  { id: "v2rayn", name: "v2rayN", icon: ICONS.v2rayN },
  { id: "v2raytun", name: "v2RayTun", icon: ICONS.v2RayTun },
  { id: "powertoys", name: "PowerToys (Preview)", icon: ICONS.powertoys },
  { id: "chatgpt", name: "ChatGPT", icon: ICONS.chatgpt },

  { id: "whatsapp", name: "WhatsApp", icon: ICONS.whatsapp },
  { id: "sota", name: "Sota Connect", icon: ICONS.sota },
  { id: "epic", name: "Epic Games Launcher", icon: ICONS.epic },
  { id: "comfy", name: "Comfy Desktop", icon: ICONS.comfy },
  { id: "solidcraft", name: "solidcraft.exe", icon: ICONS.solidcraft },
  { id: "screenlingo", name: "ScreenLingo", icon: ICONS.screenLingo },

  { id: "antigravity", name: "Antigravity", icon: ICONS.antigravity },
  { id: "incy", name: "INCY", icon: ICONS.incy },
];

export const APP_CATEGORIES: StartCategory[] = [
  {
    id: "other",
    name: "Другое",
    items: [
      { id: "cat-yandex", name: "Яндекс Браузер", icon: ICONS.yandex },
      { id: "cat-cursor", name: "Cursor", icon: ICONS.cursor },
      { id: "cat-arc", name: "Arc", icon: ICONS.arc },
      { id: "cat-comfy", name: "Comfy Desktop", icon: ICONS.comfy },
      { id: "cat-powertoys", name: "PowerToys (Preview)", icon: ICONS.powertoys },
      { id: "cat-lm", name: "LM Studio", icon: ICONS.lmStudio },
      { id: "cat-3d", name: "3D Models", icon: ICONS.doc3d },
    ],
  },
  {
    id: "social",
    name: "Социальные сети",
    items: [
      { id: "cat-tg", name: "Telegram", icon: ICONS.telegram },
      { id: "cat-wa", name: "WhatsApp", icon: ICONS.whatsapp },
      { id: "cat-tg2", name: "Telegram Desktop", icon: ICONS.telegram },
      { id: "cat-tg3", name: "Unigram", icon: ICONS.telegram },
    ],
  },
  {
    id: "productivity",
    name: "Производительность",
    items: [
      { id: "cat-exp", name: "Проводник", icon: ICONS.explorer },
      { id: "cat-devmgr", name: "Параметры", icon: ICONS.settingsDevice },
      { id: "cat-note", name: "Блокнот", icon: ICONS.notepad },
      { id: "cat-edge", name: "Microsoft Edge", icon: ICONS.edge },
      { id: "cat-chrome", name: "Google Chrome", icon: ICONS.chrome },
      { id: "cat-office", name: "Microsoft 365", icon: ICONS.office },
      { id: "cat-outlook", name: "Outlook 2016", icon: ICONS.outlook },
    ],
  },
  {
    id: "creative",
    name: "Творчество",
    items: [
      { id: "cat-bambu", name: "Bambu Studio", icon: ICONS.bambu },
      { id: "cat-blender", name: "Blender", icon: ICONS.blender },
      { id: "cat-clipchamp", name: "Clipchamp", icon: ICONS.clipchamp },
      { id: "cat-obs", name: "OBS Studio", icon: ICONS.obs },
      { id: "cat-solidcraft", name: "solidcraft.exe", icon: ICONS.solidcraft },
      { id: "cat-comfy2", name: "ComfyUI", icon: ICONS.comfy },
      { id: "cat-rubik", name: "Palette", icon: ICONS.rubik },
    ],
  },
  {
    id: "dev",
    name: "Разработка",
    items: [
      { id: "cat-gpt", name: "ChatGPT", icon: ICONS.chatgpt },
      { id: "cat-vscode", name: "VS Code", icon: ICONS.vscode },
      { id: "cat-term", name: "Терминал", icon: ICONS.terminal },
      { id: "cat-git", name: "Git Bash", icon: ICONS.git },
      { id: "cat-anti", name: "Antigravity", icon: ICONS.antigravity },
      { id: "cat-cursor2", name: "Cursor", icon: ICONS.cursor },
      { id: "cat-lumen", name: "Lumen", icon: ICONS.lumen },
    ],
  },
  {
    id: "games",
    name: "Игры",
    items: [
      { id: "cat-mp", name: "Медиаплеер", icon: ICONS.mediaPlayer },
      { id: "cat-epic", name: "Epic Games Launcher", icon: ICONS.epic },
      { id: "cat-ea", name: "EA", icon: ICONS.ea },
      { id: "cat-steam", name: "Steam", icon: ICONS.steam },
      { id: "cat-gearup", name: "GearUP Booster", icon: ICONS.gearup },
      { id: "cat-discord", name: "Discord", icon: ICONS.discord },
      { id: "cat-sota", name: "Sota Connect", icon: ICONS.sota },
    ],
  },
  {
    id: "utilities",
    name: "Утилиты",
    items: [
      { id: "cat-calc", name: "Калькулятор", icon: ICONS.calc },
      { id: "cat-lingo", name: "ScreenLingo", icon: ICONS.screenLingo },
      { id: "cat-neko", name: "nekobox.exe", icon: ICONS.nekobox },
      { id: "cat-v2n", name: "v2rayN", icon: ICONS.v2rayN },
      { id: "cat-v2t", name: "v2RayTun", icon: ICONS.v2RayTun },
      { id: "cat-incy", name: "INCY", icon: ICONS.incy },
    ],
  },
  {
    id: "system",
    name: "Система",
    items: [
      { id: "cat-sys-disp", name: "Монитор", icon: ICONS.displayTool },
      { id: "cat-sys-eo", name: "Equalizer APO", icon: ICONS.eoBox },
      { id: "cat-sys-pt", name: "PowerToys", icon: ICONS.powertoys },
      { id: "cat-sys-term", name: "PowerShell", icon: ICONS.terminal },
    ],
  },
  {
    id: "internet",
    name: "Интернет",
    items: [
      { id: "cat-net-chrome", name: "Google Chrome", icon: ICONS.chrome },
      { id: "cat-net-yandex", name: "Яндекс Браузер", icon: ICONS.yandex },
      { id: "cat-net-edge", name: "Microsoft Edge", icon: ICONS.edge },
      { id: "cat-net-spotify", name: "Spotify", icon: ICONS.spotify },
    ],
  },
];

export const ALL_APPS_FLAT: StartAppItem[] = (() => {
  const seen = new Set<string>();
  const out: StartAppItem[] = [];
  for (const item of PINNED_ITEMS) {
    if (item.folderChildren) {
      for (const child of item.folderChildren) {
        if (!seen.has(child.name.toLowerCase())) {
          seen.add(child.name.toLowerCase());
          out.push(child);
        }
      }
      continue;
    }
    if (!seen.has(item.name.toLowerCase())) {
      seen.add(item.name.toLowerCase());
      out.push(item);
    }
  }
  for (const cat of APP_CATEGORIES) {
    for (const item of cat.items) {
      if (!seen.has(item.name.toLowerCase())) {
        seen.add(item.name.toLowerCase());
        out.push({ ...item, category: cat.name });
      }
    }
  }
  return out.sort((a, b) => a.name.localeCompare(b.name, "ru"));
})();

export const RECOMMENDED_ITEMS: StartRecommendedItem[] = [
  { id: "rec-1", name: "Lumen — проект в VS Code", detail: "Недавно открыто", icon: ICONS.vscode },
  { id: "rec-2", name: "start-menu-mockup.blend", detail: "18 мин назад", icon: ICONS.blender },
  { id: "rec-3", name: "Тулбар и дизайн.md", detail: "Сегодня, 21:40", icon: ICONS.notepad },
  { id: "rec-4", name: "Bambu Studio — корпус v4", detail: "Вчера", icon: ICONS.bambu },
  { id: "rec-5", name: "Cursor — workspace", detail: "Вчера", icon: ICONS.cursor },
  { id: "rec-6", name: "Загрузки (mk)", detail: "2 дня назад", icon: ICONS.folder },
];
