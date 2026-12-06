import { coreEn, coreZh } from "./core";
import { ui01En, ui01Zh } from "./ui01";
import { ui02En, ui02Zh } from "./ui02";
import { ui03En, ui03Zh } from "./ui03";
import { ui04En, ui04Zh } from "./ui04";
import { ui05En, ui05Zh } from "./ui05";
import { ui06En, ui06Zh } from "./ui06";
import { ui07En, ui07Zh } from "./ui07";
import { ui08En, ui08Zh } from "./ui08";
import { ui09En, ui09Zh } from "./ui09";
import { ui10En, ui10Zh } from "./ui10";
import { ui11En, ui11Zh } from "./ui11";
import { ui12En, ui12Zh } from "./ui12";
import { statsUxEn, statsUxZh } from "./statsUx";
import { chartVisualsEn, chartVisualsZh } from "./chartVisuals";

export const zh = { ...coreZh, ...ui01Zh, ...ui02Zh, ...ui03Zh, ...ui04Zh, ...ui05Zh, ...ui06Zh, ...ui07Zh, ...ui08Zh, ...ui09Zh, ...ui10Zh, ...ui11Zh, ...ui12Zh, ...statsUxZh, ...chartVisualsZh };
export const en: { [K in keyof typeof zh]: string } = { ...coreEn, ...ui01En, ...ui02En, ...ui03En, ...ui04En, ...ui05En, ...ui06En, ...ui07En, ...ui08En, ...ui09En, ...ui10En, ...ui11En, ...ui12En, ...statsUxEn, ...chartVisualsEn };
export type MessageKey = keyof typeof zh;
