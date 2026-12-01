import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createGameArt, hashString, selectGameArtImageUrl } from './gameArt.ts';

const game = {
  id: 'fusion::demo-game',
  platform: 'pc',
  title: 'Demo Package Entry'
};

describe('generated game art', () => {
  it('is deterministic for the same entry', () => {
    assert.deepEqual(createGameArt(game), createGameArt(game));
  });

  it('changes when identity changes', () => {
    assert.notDeepEqual(
      createGameArt(game).posterStyle,
      createGameArt({ ...game, id: 'fusion::other-game' }).posterStyle
    );
  });

  it('gives fallback hero art a structured focal treatment', () => {
    const heroStyle = createGameArt(game).heroStyle.backgroundImage;
    assert.match(heroStyle, /radial-gradient/);
    assert.match(heroStyle, /linear-gradient/);
  });

  it('creates stable unsigned hashes', () => {
    assert.equal(hashString('Fusion Launcher'), hashString('Fusion Launcher'));
    assert.ok(hashString('Fusion Launcher') >= 0);
  });

  it('rejects placeholder cover URLs and keeps valid URLs', () => {
    assert.equal(selectGameArtImageUrl('https://example.com/cover.png'), 'https://example.com/cover.png');
    assert.equal(selectGameArtImageUrl('https://images.example.com/...png'), null);
    assert.equal(selectGameArtImageUrl(null), null);
  });
});
