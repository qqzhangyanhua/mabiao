import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SafeMarkdown } from "./safeMarkdown";

describe("SafeMarkdown", () => {
  it("renders emphasis and keeps raw html as text", () => {
    const { container } = render(
      <SafeMarkdown text={"看 **重点** 和 `code`\n\n<script>alert(1)</script>"} />,
    );
    expect(screen.getByText("重点").tagName).toBe("STRONG");
    expect(screen.getByText("code").tagName).toBe("CODE");
    expect(container.querySelector("script")).toBeNull();
    expect(container.textContent).toContain("<script>alert(1)</script>");
  });
});
