import type { OfficialQuotaDto } from "../types";

/** 单行刷新的落点：父状态既可以是整份快照，也可以是基于当前快照的更新函数。 */
export type OfficialQuotaSink = (
  next: OfficialQuotaDto | ((prev: OfficialQuotaDto | null) => OfficialQuotaDto | null),
) => void;

/**
 * 把一次「只刷新这一行」的返回并回当前快照。
 *
 * 后端返回的是整份快照，而且是在通知发出前拍的。两行同时刷新时，后返回的那份
 * 可能还没看见另一行刚写进去的结果。这里只采纳被刷新的那一行，其余行留在当前快照上。
 */
export function applyProviderRefresh(
  current: OfficialQuotaDto | null,
  incoming: OfficialQuotaDto,
  provider: string,
): OfficialQuotaDto {
  if (!current) {
    return incoming;
  }
  const row = incoming.rows.find((item) => item.provider === provider);
  if (!row) {
    return current;
  }
  const exists = current.rows.some((item) => item.provider === provider);
  return {
    ...current,
    rows: exists
      ? current.rows.map((item) => (item.provider === provider ? row : item))
      : [...current.rows, row],
  };
}
