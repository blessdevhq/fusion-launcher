export const PLATFORMS = [
  'pc',
  'switch',
  'nes',
  'snes',
  'n64',
  'gba',
  'nds',
  'gamecube',
  'wii',
  'ps1',
  'ps2',
  'ps3',
  'psp',
  'genesis',
  'saturn',
  'dreamcast'
] as const;

export type Platform = (typeof PLATFORMS)[number];

export const PLATFORM_LABELS: Record<Platform, string> = {
  pc: 'PC',
  switch: 'Nintendo Switch',
  nes: 'NES / Famicom',
  snes: 'Super Nintendo',
  n64: 'Nintendo 64',
  gba: 'Game Boy Advance',
  nds: 'Nintendo DS',
  gamecube: 'GameCube',
  wii: 'Wii',
  ps1: 'PlayStation 1',
  ps2: 'PlayStation 2',
  ps3: 'PlayStation 3',
  psp: 'PSP',
  genesis: 'Sega Genesis / Mega Drive',
  saturn: 'Sega Saturn',
  dreamcast: 'Sega Dreamcast'
};
