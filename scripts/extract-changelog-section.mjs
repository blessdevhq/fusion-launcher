import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

/**
 * Extracts the body under a `## <tag>` heading from a Keep-a-Changelog style
 * markdown file, stopping at the next `## ` heading or EOF.
 */
export function extractChangelogSection(markdown, tag) {
  const normalizedTag = String(tag ?? '').trim();
  if (!normalizedTag) {
    throw new Error('Release tag must not be empty.');
  }

  const lines = String(markdown ?? '').replace(/\r\n/g, '\n').split('\n');
  const heading = `## ${normalizedTag}`;
  const startIdx = lines.findIndex((line) => line.trim() === heading);
  if (startIdx === -1) {
    throw new Error(`Changelog heading not found: ${heading}`);
  }

  let endIdx = lines.length;
  for (let i = startIdx + 1; i < lines.length; i += 1) {
    if (lines[i].startsWith('## ')) {
      endIdx = i;
      break;
    }
  }

  const body = lines.slice(startIdx + 1, endIdx).join('\n').trim();
  if (!body) {
    throw new Error(`Changelog section is empty: ${heading}`);
  }
  return body;
}

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 1) {
    const token = argv[i];
    if (token === '--changelog' || token === '--tag') {
      const value = argv[i + 1];
      if (!value) throw new Error(`Missing value for ${token}`);
      args[token.slice(2)] = value;
      i += 1;
    } else {
      throw new Error(`Unknown argument: ${token}`);
    }
  }
  return args;
}

async function runCli() {
  const { changelog = 'CHANGELOG.md', tag } = parseArgs(process.argv.slice(2));
  if (!tag) {
    throw new Error('Usage: node scripts/extract-changelog-section.mjs --tag <vX.Y.Z[-beta.N]> [--changelog CHANGELOG.md]');
  }
  const content = await readFile(changelog, 'utf8');
  const section = extractChangelogSection(content, tag);
  process.stdout.write(`${section}\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await runCli();
}
