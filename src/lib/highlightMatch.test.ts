import { describe, expect, it } from "vitest";
import { splitHighlight } from "./highlightMatch";


describe("splitHighlight", () => {
  it("splits the first case-insensitive hit", () => {
    expect(splitHighlight("Changed AUTH in login", "auth")).toEqual({
      before: "Changed ",
      match: "AUTH",
      after: " in login",
    });
  });

  it("returns null when the query is missing", () => {
    expect(splitHighlight("hello", "auth")).toBeNull();
    expect(splitHighlight("hello", "  ")).toBeNull();
  });

  it("highlights 2-char CJK and camelCase fragments", () => {
    expect(splitHighlight("这次重构了鉴权与缓存模块", "鉴权")).toEqual({
      before: "这次重构了",
      match: "鉴权",
      after: "与缓存模块",
    });
    expect(splitHighlight("const token = useAuth();", "auth")).toEqual({
      before: "const token = use",
      match: "Auth",
      after: "();",
    });
  });

  it("highlights percent-encoded URL fragments when searching decoded terms", () => {
    expect(
      splitHighlight("参考 https://example.com/docs/%E7%99%BB%E5%BD%95?tab=1", "登录"),
    ).toEqual({
      before: "参考 https://example.com/docs/",
      match: "%E7%99%BB%E5%BD%95",
      after: "?tab=1",
    });
    expect(
      splitHighlight("https://example.com/docs/%e9%87%8d%e6%9e%84/api", "重构"),
    ).toEqual({
      before: "https://example.com/docs/",
      match: "%e9%87%8d%e6%9e%84",
      after: "/api",
    });
    expect(splitHighlight("https://example.com/q=hello%20world&ok=1", "hello world")).toEqual({
      before: "https://example.com/q=",
      match: "hello%20world",
      after: "&ok=1",
    });
    expect(splitHighlight("call https://example.com/use%41uth()", "auth")).toEqual({
      before: "call https://example.com/use",
      match: "%41uth",
      after: "()",
    });
  });

  it("highlights decoded plain text when searching a percent-encoded query", () => {
    expect(splitHighlight("这次重构了登录鉴权模块", "%E7%99%BB%E5%BD%95")).toEqual({
      before: "这次重构了",
      match: "登录",
      after: "鉴权模块",
    });
    expect(
      splitHighlight("https://example.com/docs/%E7%99%BB%E5%BD%95", "%E7%99%BB%E5%BD%95"),
    ).toEqual({
      before: "https://example.com/docs/",
      match: "%E7%99%BB%E5%BD%95",
      after: "",
    });
    expect(
      splitHighlight("https://example.com/docs/%E7%99%BB%E5%BD%95", "docs%2F%E7%99%BB%E5%BD%95"),
    ).toEqual({
      before: "https://example.com/",
      match: "docs/%E7%99%BB%E5%BD%95",
      after: "",
    });
  });

  it("handles malformed percent sequences without throwing", () => {
    expect(splitHighlight("100% done %ZZ %FF%E7%99%BB%E5%BD%95!", "登录")).toEqual({
      before: "100% done %ZZ %FF",
      match: "%E7%99%BB%E5%BD%95",
      after: "!",
    });
    expect(splitHighlight("100% done", "%ZZ")).toBeNull();
  });
});
