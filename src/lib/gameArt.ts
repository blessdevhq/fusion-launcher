const PALETTES = [
  ['#0A0A0B', '#2f6f45', '#5CE68C'],
  ['#111315', '#2f6b62', '#3BD6C6'],
  ['#141416', '#3f5f48', '#a1a1a6'],
  ['#121418', '#46516a', '#5CE68C'],
  ['#101512', '#384a3e', '#f5f5f7'],
  ['#0f1110', '#1f7a56', '#ffb84b']
] as const;

export interface GeneratedGameArt {
  palette: readonly [string, string, string];
  posterStyle: Record<string, string>;
  heroStyle: Record<string, string>;
  initials: string;
}

export function createGameArt(game: { id: string; title: string; platform: string }): GeneratedGameArt {
  const seed = hashString(`${game.id}:${game.platform}:${game.title}`);
  const palette = PALETTES[seed % PALETTES.length];
  const angle = 120 + (seed % 80);
  const focalX = 60 + (seed % 24);
  const initials = game.title
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 3)
    .map((word) => word[0]?.toUpperCase())
    .join('') || game.platform.slice(0, 3).toUpperCase();

  const posterPattern = [
    `linear-gradient(${angle}deg, ${palette[1]}cc 0%, transparent 38%)`,
    `linear-gradient(${angle + 62}deg, transparent 12%, ${palette[2]}88 48%, transparent 76%)`,
    `linear-gradient(180deg, ${palette[0]}, #0A0A0B 88%)`
  ].join(', ');

  const heroPattern = [
    `radial-gradient(ellipse 48% 94% at ${focalX}% 44%, ${palette[1]}b8 0%, ${palette[1]}54 34%, transparent 76%)`,
    `linear-gradient(${angle - 28}deg, transparent 34%, ${palette[2]}40 62%, transparent 88%)`,
    `linear-gradient(100deg, #0A0A0B 0%, ${palette[0]} 38%, ${palette[1]} 100%)`
  ].join(', ');

  return {
    palette,
    initials,
    posterStyle: {
      backgroundImage: posterPattern
    },
    heroStyle: {
      backgroundImage: heroPattern
    }
  };
}

export function selectGameArtImageUrl(coverImageUrl?: string | null): string | null {
  return coverImageUrl && !coverImageUrl.includes('...') ? coverImageUrl : null;
}

export function hashString(input: string): number {
  let hash = 2166136261;
  for (let index = 0; index < input.length; index += 1) {
    hash ^= input.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}
