import { beforeEach } from "vitest";
import { LOCALE_KEY } from "./i18n/locale";

beforeEach(() => {
  localStorage.setItem(LOCALE_KEY, "zh-CN");
  document.documentElement.lang = "zh-CN";
});
