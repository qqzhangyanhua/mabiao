import type { Locale } from "./locale";
import type { Widen } from "./widen";
import { enCommon } from "./en/common";
import { enViews } from "./en/views";
import { zhCommon } from "./zh/common";
import { zhViews } from "./zh/views";

const zh = { ...zhCommon, ...zhViews };
const en = { ...enCommon, ...enViews };

type Zh = typeof zh;
type En = typeof en;

/** 缺键或多余键都会在这里编译失败。 */
const zhMatchesEn: Widen<En> = zh;
const enMatchesZh: Widen<Zh> = en;
void zhMatchesEn;
void enMatchesZh;

export type Catalog = Widen<Zh>;

export function catalogOf(locale: Locale): Catalog {
  return locale === "en" ? en : zh;
}
