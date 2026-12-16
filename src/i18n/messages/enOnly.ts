import { carryEn } from "./carry";
import { chartVisualsEn } from "./chartVisuals";
import { coreEn } from "./core";
import { reportAnnualEn } from "./reportAnnual";
import { reportMetricsEn } from "./reportMetrics";
import { statsUxEn } from "./statsUx";
import { ui01En } from "./ui01";
import { ui02En } from "./ui02";
import { ui03En } from "./ui03";
import { ui04En } from "./ui04";
import { ui05En } from "./ui05";
import { ui06En } from "./ui06";
import { ui07En } from "./ui07";
import { ui08En } from "./ui08";
import { ui09En } from "./ui09";
import { ui10En } from "./ui10";
import { ui11En } from "./ui11";
import { ui12En } from "./ui12";
import { ui13En } from "./ui13";
import { ui14En } from "./ui14";
import { ui15En } from "./ui15";

/** 仅含英文词条，供生产环境按需加载（中文值与键相同，运行时无需打包 zh 映射）。 */
export const enOnly: Record<string, string> = {
  ...coreEn,
  ...carryEn,
  ...ui01En,
  ...ui02En,
  ...ui03En,
  ...ui04En,
  ...ui05En,
  ...ui06En,
  ...ui07En,
  ...ui08En,
  ...ui09En,
  ...ui10En,
  ...ui11En,
  ...ui12En,
  ...ui13En,
  ...ui14En,
  ...ui15En,
  ...statsUxEn,
  ...chartVisualsEn,
  ...reportAnnualEn,
  ...reportMetricsEn,
};
