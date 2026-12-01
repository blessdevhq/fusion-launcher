import type { FusionCatalogEntry, FusionOperationProgress } from '../types/fusionSource.ts';
import { buildUnifiedLibraryItems, selectUnifiedLibraryItems, type LibraryFilter, type LibrarySort } from './unifiedLibrary.ts';

export function selectFusionCatalog(
  entries: FusionCatalogEntry[],
  filter: LibraryFilter,
  query: string,
  sort: LibrarySort,
  operations: Record<string, FusionOperationProgress>
) {
  return selectUnifiedLibraryItems(buildUnifiedLibraryItems(entries, operations), filter, query, sort)
    .map((item) => item.game);
}
