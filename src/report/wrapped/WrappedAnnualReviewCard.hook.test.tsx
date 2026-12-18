import { AnnualStoryActions } from "../../components/AnnualStoryActions";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setActiveLocale } from "../../i18n/runtime";
import { extremeReportDto } from "../../lib/reportExtremeFixtures";
import { toPosterViewModel } from "../../lib/reportCopy";
import { statisticsGallery } from "../../lib/wrappedAnnualCards";
import { toWrappedViewModel } from "../../lib/wrappedCopy";
import { renderWrappedCardSvg, renderWrappedLongPosterSvg } from "./svg";
import { WrappedCard } from "./WrappedCard";
import { WrappedLongPoster } from "./WrappedLongPoster";

function yearDto(withPriorYear: boolean) {
  const base = extremeReportDto();
  return extremeReportDto({
    period_kind: "year",
    start_date: "2024-01-01",
    end_date: "2024-02-29",
    is_in_progress: true,
    wrapped: {
      ...base.wrapped,
      annual_review: {
        quarters: [{ quarter: 1, total_tokens: 80, active_days: 2 }],
        comparison: withPriorYear
          ? {
              start_date: "2023-01-01",
              end_date: "2023-02-28",
              total_tokens: { current: 80, previous: 40, change_ratio: 1 },
              output_tokens: { current: 15, previous: 0, change_ratio: null },
              sessions: { current: 1, previous: 2, change_ratio: -0.5 },
              active_days: { current: 2, previous: 2, change_ratio: 0 },
            }
          : null,
      },
      cards_manifest: [...base.wrapped.cards_manifest, { id: "annual_review", enabled: true }],
    },
  });
}

describe("annual report review", () => {
  afterEach(() => {
    cleanup();
    setActiveLocale("zh-CN");
  });

  it("shows the same comparison in the report card, long poster and SVG", () => {
    setActiveLocale("en");
    const data = toWrappedViewModel(yearDto(true))!;
    render(
      <WrappedCard
        data={data}
        cardId="annual_review"
        skinId="wrapped-midnight"
        stepIndex={3}
        totalSteps={7}
      />,
    );
    expect(screen.getByText("https://mabiao.dev")).toBeTruthy();
    expect(document.querySelector(".wc-head")?.textContent).toContain("https://mabiao.dev");
    expect(document.querySelector(".wc-foot")?.textContent).not.toContain("mabiao.dev");
    const comparison = screen.getByRole("table", { name: "Year-over-year comparison" });
    expect(within(comparison).getByText("+100%")).toBeTruthy();
    expect(within(comparison).getByText("-50%")).toBeTruthy();
    expect(within(comparison).getByText("—")).toBeTruthy();
    expect(screen.queryByText("Q2")).toBeNull();
    cleanup();

    render(<WrappedLongPoster data={data} skinId="wrapped-midnight" />);
    expect(screen.getByText("https://mabiao.dev")).toBeTruthy();
    expect(document.querySelector(".wc-head")?.textContent).toContain("https://mabiao.dev");
    expect(document.querySelector(".wc-foot")?.textContent).not.toContain("mabiao.dev");
    expect(screen.getByText("Prior period · Jan 1 – Feb 28, 2023")).toBeTruthy();
    const exports = [
      renderWrappedCardSvg(data, "annual_review", "wrapped-midnight", "16:9"),
      renderWrappedLongPosterSvg(data, "wrapped-midnight"),
    ];
    for (const svg of exports) {
      const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
      expect(doc.querySelector("parsererror")).toBeNull();
      expect(doc.documentElement.textContent).toContain("https://mabiao.dev");
      expect(doc.documentElement.textContent).toContain("Year-over-year comparison");
      expect(doc.documentElement.textContent).toContain("+100%");
    }
  });

  it("keeps sub-1% active sources as <1% across cards, posters, and SVG exports", () => {
    const dto = yearDto(false);
    dto.sources = [
      { name: "claude", pct: 100 },
      { name: "codebuddy", pct: 0 },
    ];
    const data = toWrappedViewModel(dto)!;
    expect(data.cover.sources.map((source) => [source.slug, source.pctLabel])).toEqual([
      ["claude", "100%"],
      ["codebuddy", "<1%"],
    ]);
    expect(data.overview.sources.map((source) => [source.slug, source.pctLabel])).toEqual([
      ["claude", "100%"],
      ["codebuddy", "<1%"],
    ]);
    expect(toPosterViewModel(dto)?.sources.map((source) => [source.label, source.pct])).toEqual([
      ["Claude Code", 100],
      ["CodeBuddy", 0],
    ]);
    render(<WrappedLongPoster data={data} skinId="wrapped-midnight" />);
    expect(screen.getByText("CodeBuddy <1%")).toBeTruthy();
    const overviewSvg = renderWrappedCardSvg(data, "overview", "wrapped-midnight");
    const longSvg = renderWrappedLongPosterSvg(data, "wrapped-midnight");
    expect(overviewSvg).toContain("CodeBuddy");
    expect(overviewSvg).toContain("&lt;1%");
    expect(longSvg).toContain("CodeBuddy");
    expect(longSvg).toContain("&lt;1%");
  });

  it("renders annual medals and AI partners without the project activity strip", () => {
    const dto = yearDto(true);
    const modelDays = { baseline: "hidden-daily-model", privacy: "Model-01" };
    const modelHeavy = { baseline: "hidden-heavy-model", privacy: "Model-02" };
    dto.wrapped.annual_review = {
      ...dto.wrapped.annual_review!,
      sparse_comparison: true,
      history: [
        { year: 2024, active_months: 2, active_days: 2, total_tokens: 80, daily_average: 40 },
        { year: 2023, active_months: 1, active_days: 1, total_tokens: 40, daily_average: 40 },
      ],
      leaders: [
        {
          model: modelDays,
          active_days: 18,
          total_tokens: 30,
          share_pct: 38,
          most_days: true,
          most_tokens: false,
        },
        {
          model: modelHeavy,
          active_days: 4,
          total_tokens: 50,
          share_pct: 62,
          most_days: false,
          most_tokens: true,
        },
      ],
      monthly_models: [modelDays, modelDays],
      highlights: [{ date: "2024-02-29", milestone: 100, sessions: 8, tied: true, streak: 2 }],
      marathon: {
        date: "2024-02-20",
        source: "claude",
        turn_count: 42,
        total_tokens: 64_000,
        duration_minutes: 135,
        project: { baseline: "hidden-marathon-proj", privacy: "Project-01" },
      },
      projects: [
        {
          name: { baseline: "hidden-project", privacy: "Project-99" },
          monthly_days: [5, 12],
          consecutive_years: 2,
        },
      ],
    };
    dto.wrapped.cards_manifest.push(
      { id: "annual_moments", enabled: true },
      { id: "annual_journey", enabled: true },
    );
    const data = toWrappedViewModel(dto, { privacyMask: true })!;
    expect(data.enabledCards.slice(0, 6)).toEqual([
      "cover",
      "overview",
      "annual_review",
      "rhythm",
      "annual_moments",
      "annual_journey",
    ]);

    render(
      <WrappedCard
        data={data}
        cardId="annual_journey"
        skinId="wrapped-midnight"
        stepIndex={6}
        totalSteps={8}
      />,
    );
    expect(screen.getByText("AI 搭档羁绊")).toBeTruthy();
    expect(screen.getByText("Model-01")).toBeTruthy();
    expect(screen.queryByText(/年度死磕项目|Project-99/)).toBeNull();
    cleanup();

    render(<WrappedLongPoster data={data} skinId="wrapped-midnight" />);
    expect(screen.getByText("记录较少，已隐藏同比百分比")).toBeTruthy();
    expect(screen.queryByText("+100%")).toBeNull();
    expect(screen.getByText("年度极值勋章")).toBeTruthy();
    expect(screen.getByText("已解锁 4 枚")).toBeTruthy();
    expect(document.querySelectorAll("[data-medal-kind]")).toHaveLength(4);
    expect(document.querySelector('[data-medal-kind="milestone"] .wc-medal-emblem svg')).toBeTruthy();
    expect(document.querySelector('[data-medal-kind="marathon"] .wc-medal-emblem svg')).toBeTruthy();
    expect(screen.getByText("第 100 个活跃日")).toBeTruthy();
    expect(screen.getByText("单日 8 场会话")).toBeTruthy();
    expect(screen.getByText("连续 42 轮拉锯")).toBeTruthy();
    expect(screen.getByText("AI 搭档羁绊")).toBeTruthy();
    expect(screen.getByText("最长情日常搭子")).toBeTruthy();
    expect(screen.getByText("重火力攻坚王牌")).toBeTruthy();
    expect(screen.queryByText(/年度死磕项目|Project-99/)).toBeNull();
    expect(screen.queryByText(/hidden-/)).toBeNull();

    const long = renderWrappedLongPosterSvg(data, "wrapped-midnight");
    expect(long).toContain("Model-01");
    expect(long).toContain("Model-02");
    expect(long).not.toMatch(/年度死磕项目|Project-99/);
    expect(long).toContain("连续 42 轮拉锯");
    expect(long).toContain("已解锁 4 枚");
    expect(long).not.toContain("hidden-");

    for (const aspect of ["1:1", "3:4", "9:16", "16:9"] as const) {
      const journeySvg = renderWrappedCardSvg(data, "annual_journey", "wrapped-midnight", aspect);
      const journeyDoc = new DOMParser().parseFromString(journeySvg, "image/svg+xml");
      expect(journeyDoc.querySelector("parsererror")).toBeNull();
      expect(journeySvg).toContain("AI 搭档羁绊");
      expect(journeySvg).not.toMatch(/年度死磕项目|Project-99/);
      expect(journeySvg).toContain("1–2 · Model-01");
      expect(journeySvg).not.toContain("hidden-");

      const momentsSvg = renderWrappedCardSvg(data, "annual_moments", "wrapped-daylight", aspect);
      const momentsDoc = new DOMParser().parseFromString(momentsSvg, "image/svg+xml");
      expect(momentsDoc.querySelector("parsererror")).toBeNull();
      expect(momentsSvg).toContain("年度极值勋章");
      expect(momentsSvg).toContain("已解锁 4 枚");
      expect(momentsSvg).toContain("连续 42 轮拉锯");
      expect(momentsSvg).not.toContain("hidden-");
    }

    // 只分享统计（statisticsGallery）：保留 annual_moments 但剥离项目名，移除 annual_journey
    const unmasked = toWrappedViewModel(dto, { privacyMask: false })!;
    const statsOnly = statisticsGallery(unmasked);
    expect(statsOnly.enabledCards).toContain("annual_moments");
    expect(statsOnly.enabledCards).not.toContain("annual_journey");
    const statsMomentsSvg = renderWrappedCardSvg(statsOnly, "annual_moments", "wrapped-midnight");
    expect(statsMomentsSvg).not.toContain("hidden-marathon-proj");
    expect(statsMomentsSvg).toContain("连续 42 轮拉锯");

    // 故事流 annual_moments 互动按钮可直达高光日工作时间线
    cleanup();
    const onOpenDay = vi.fn();
    render(
      <AnnualStoryActions
        review={dto.wrapped.annual_review}
        card="annual_moments"
        disabled={false}
        onOpenDay={onOpenDay}
      />,
    );
    fireEvent.click(screen.getByText("打开 2024-02-29 工作时间线"));
    expect(onOpenDay).toHaveBeenCalledWith("2024-02-29");

    dto.wrapped.annual_review.leaders = [];
    expect(toWrappedViewModel(dto)?.enabledCards).not.toContain("annual_journey");
  });

  it("renders upgraded annual persona (AI Orchestrator, dual tags, 5D spectrum, signature gear) and 04:59 golden hour story & fallbacks", () => {
    const base = yearDto(false);
    const dto = {
      ...base,
      sources: [
        { name: "claude", pct: 48 },
        { name: "codex", pct: 32 },
        { name: "gemini", pct: 20 },
      ],
      models: ["claude-opus-4-6", "gpt-5.4", "gemini-2.5-pro", "claude-sonnet-5"],
      wrapped: {
        ...base.wrapped,
        late_night: {
          ...base.wrapped.late_night!,
          latest_time: "04:59",
          latest_hour: 4,
          latest_minute: 59,
          kind: "early_inspiration" as const,
        },
        persona: {
          ...base.wrapped.persona!,
          id: "polyglot_orchestrator" as const,
          secondary_id: "night_architect" as const,
          source_count: 3,
          model_count: 4,
          top_source: "claude",
          top_model: { baseline: "claude-opus-4-6", privacy: "Model-01" },
          traits: [
            {
              kind: "source_diversity" as const,
              source_count: 3,
              top_source: "claude",
              top_source_pct: 48,
            },
            {
              kind: "model_diversity" as const,
              model_count: 4,
              top_model: { baseline: "claude-opus-4-6", privacy: "Model-01" },
              top_model_pct: 45,
            },
          ],
          spectrum: {
            orchestration: 96,
            depth: 74,
            night_flow: 78,
            cache_craft: 65,
            cadence: 82,
          },
        },
      },
    };

    const vm = toWrappedViewModel(dto)!;
    expect(vm.persona.badgeLabel).toBe("2024 年度开发人格");
    expect(vm.persona.title).toBe("AI 编排大师");
    expect(vm.persona.secondaryBadge).toBe("× 深夜架构师");
    expect(vm.persona.loadoutLabel).toBe("黄金装备 · Claude Code × claude-opus-4-6");
    expect(vm.persona.spectrum).toHaveLength(5);
    expect(vm.lateNight?.cardPill).toBe("年度黄金时刻 · 破晓");
    expect(vm.lateNight?.storyHeadline).toBe("当城市还在沉睡，你已经开始了新的开发任务。");

    render(
      <WrappedCard
        data={vm}
        cardId="late_night"
        skinId="wrapped-midnight"
        stepIndex={5}
        totalSteps={8}
      />,
    );
    expect(screen.getByText("04:59")).toBeTruthy();
    expect(screen.getByText("当城市还在沉睡，你已经开始了新的开发任务。")).toBeTruthy();
    expect(screen.getByText("破晓早启")).toBeTruthy();
    cleanup();

    // 无熬夜用户的晨光兜底（golden_dawn）
    const dawnVm = toWrappedViewModel({
      ...dto,
      wrapped: {
        ...dto.wrapped,
        late_night: {
          ...dto.wrapped.late_night,
          latest_time: "06:18",
          latest_hour: 6,
          latest_minute: 18,
          kind: "golden_dawn",
        },
      },
    })!;
    expect(dawnVm.lateNight?.cardPill).toBe("年度黄金时刻 · 晨光");
    expect(dawnVm.lateNight?.cutoffAnnotation).toContain("全年无 00:00–04:59 熬夜记录");

    const personaSvg = renderWrappedCardSvg(vm, "persona", "wrapped-midnight", "16:9");
    const doc = new DOMParser().parseFromString(personaSvg, "image/svg+xml");
    expect(doc.querySelector("parsererror")).toBeNull();
    expect(personaSvg).toContain("AI 编排大师");
    expect(personaSvg).toContain("× 深夜架构师");
    expect(personaSvg).toContain("五维开发风格光谱");
  });

  it("leaves future dates blank and preserves source colors on SVG heatmaps", () => {
    const dto = yearDto(false);
    const rhythm = dto.wrapped.rhythm!;
    rhythm.days = [
      { date: "2024-02-29", total_tokens: 80, session_count: 2, top_source: "claude", level: 3 },
    ];
    const data = toWrappedViewModel(dto)!;
    expect(data.rhythm!.heatmapColumns.flat().filter((c) => c.inRange)).toHaveLength(60);
    data.rhythm!.sourceMode = true;
    const svg = renderWrappedCardSvg(data, "rhythm", "wrapped-midnight");
    expect(svg).toContain(
      'fill="' + data.rhythm!.heatmapSources[0].color + '" fill-opacity="0.82"',
    );
  });

  it("reveals the winning month only after the user guesses", () => {
    const review = {
      ...yearDto(false).wrapped.annual_review!,
      quiz_month: 2,
      monthly_models: [null, null],
    };
    render(<AnnualStoryActions review={review} card="annual_review" disabled={false} />);
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "2" } });
    fireEvent.click(screen.getByText("揭晓答案"));
    expect(screen.getByText(/答对了/)).toBeTruthy();
  });

  it("hides quarterly usage and keeps comparison note when prior comparison is unavailable", () => {
    const dto = yearDto(false);
    const data = toWrappedViewModel(dto)!;
    render(<WrappedLongPoster data={data} skinId="wrapped-midnight" />);
    expect(screen.queryByRole("table", { name: "季度用量" })).toBeNull();
    expect(screen.getByText("上年同期暂无消耗记录")).toBeTruthy();
    expect(screen.queryByRole("table", { name: "上年同期对比" })).toBeNull();
    expect(toWrappedViewModel({ ...dto, period_kind: "month" })?.enabledCards).not.toContain(
      "annual_review",
    );
  });

  it("renders annual review pill and colored YoY delta badges without quarterly table", () => {
    const dto = yearDto(true);
    const data = toWrappedViewModel(dto)!;
    const { container } = render(
      <WrappedCard
        data={data}
        cardId="annual_review"
        skinId="wrapped-midnight"
        stepIndex={2}
        totalSteps={8}
      />,
    );
    expect(screen.getByText("年度回顾")).toBeTruthy();
    expect(screen.queryByRole("table", { name: "季度用量" })).toBeNull();
    expect(container.querySelector(".wc-delta-pill.is-up")?.textContent).toBe("+100%");
    expect(container.querySelector(".wc-delta-pill.is-down")?.textContent).toBe("-50%");
  });

  it("overlays Cursor account activity onto the rhythm heatmap with disclosure note and legend", () => {
    const dto = yearDto(false);
    const rhythm = dto.wrapped.rhythm!;
    rhythm.days = [
      { date: "2024-02-29", total_tokens: 80, session_count: 2, top_source: "claude", level: 3 },
    ];
    rhythm.heatmap_days = [
      { date: "2024-01-15", total_tokens: 200, session_count: 0, top_source: "cursor", level: 4 },
      { date: "2024-02-29", total_tokens: 80, session_count: 2, top_source: "claude", level: 2 },
    ];
    const data = toWrappedViewModel(dto)!;
    expect(data.rhythm?.cursorHeatmapOverlay).toBe(true);
    expect(data.rhythm?.heatmapSources.some((s) => s.slug === "cursor")).toBe(true);

    render(
      <WrappedCard
        data={data}
        cardId="rhythm"
        skinId="wrapped-midnight"
        stepIndex={2}
        totalSteps={6}
      />,
    );
    expect(
      screen.getByText("热力图已叠加 Cursor 账号活跃，不计入上方本机总 Token 与活跃天数"),
    ).toBeTruthy();

    data.rhythm!.sourceMode = true;
    const svg = renderWrappedCardSvg(data, "rhythm", "wrapped-midnight");
    expect(svg).toContain("Cursor");
    expect(svg).toContain("热力图已叠加 Cursor 账号活跃");
  });

  it("keeps all >=3% heatmap sources beyond top 5, omits <3% from heatmap legend, and lets users isolate secondary source days", () => {
    const dto = yearDto(false);
    dto.sources = [
      { name: "codex", pct: 32 },
      { name: "grok", pct: 24 },
      { name: "agy", pct: 15 },
      { name: "omp", pct: 10 },
      { name: "factory", pct: 8 },
      { name: "claude", pct: 6 },
      { name: "opencode", pct: 3 },
      { name: "dsh", pct: 2 },
      { name: "pi", pct: 0 },
    ];
    dto.wrapped.rhythm!.days = [
      {
        date: "2024-01-01",
        total_tokens: 1000,
        session_count: 1,
        top_source: "codex",
        sources: [
          { source: "codex", total_tokens: 800 },
          { source: "claude", total_tokens: 200 },
        ],
        level: 4,
      },
      { date: "2024-01-02", total_tokens: 900, session_count: 1, top_source: "grok", level: 4 },
      { date: "2024-01-03", total_tokens: 800, session_count: 1, top_source: "agy", level: 3 },
      { date: "2024-01-04", total_tokens: 700, session_count: 1, top_source: "omp", level: 3 },
      { date: "2024-01-05", total_tokens: 600, session_count: 1, top_source: "factory", level: 2 },
      {
        date: "2024-01-06",
        total_tokens: 500,
        session_count: 1,
        top_source: "claude",
        sources: [
          { source: "claude", total_tokens: 450 },
          { source: "opencode", total_tokens: 40 },
          { source: "pi", total_tokens: 10 },
        ],
        level: 2,
      },
      { date: "2024-01-07", total_tokens: 400, session_count: 1, top_source: "dsh", level: 1 },
    ];
    const data = toWrappedViewModel(dto)!;
    expect(data.rhythm?.heatmapSources.map((s) => s.slug)).toEqual([
      "codex",
      "grok",
      "agy",
      "omp",
      "factory",
      "claude",
      "opencode",
    ]);
    expect(data.rhythm?.heatmapSources.find((s) => s.slug === "claude")?.hasTopDay).toBe(true);
    expect(data.rhythm?.heatmapSources.find((s) => s.slug === "opencode")?.hasTopDay).toBe(false);
    // <3% 来源仍在总览来源占比里展示，仅不占热力图图例
    expect(data.overview.sources.map((s) => [s.slug, s.pctLabel])).toContainEqual(["dsh", "2%"]);
    expect(data.overview.sources.map((s) => [s.slug, s.pctLabel])).toContainEqual(["pi", "<1%"]);

    render(
      <WrappedCard
        data={data}
        cardId="rhythm"
        skinId="wrapped-midnight"
        stepIndex={2}
        totalSteps={6}
      />,
    );
    fireEvent.click(screen.getByRole("radio", { name: "按主力来源" }));
    const claudeBtn = screen.getByRole("button", { name: "Claude Code" });
    expect(claudeBtn).toBeTruthy();
    expect(screen.getByRole("button", { name: "OpenCode" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "DeepSeek Harness" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Pi" })).toBeNull();

    // 默认 tooltip 含单日按来源拆分明细
    const titles = [...document.querySelectorAll(".wc-heatmap-svg title")].map(
      (node) => node.textContent ?? "",
    );
    expect(titles.some((text) => text.includes("2024-01-01") && text.includes("Claude Code 200"))).toBe(true);

    // 点击图例中的 Claude Code 后，原本被 Codex 盖住的 2024-01-01 也点亮为 Claude 色
    fireEvent.click(claudeBtn);
    expect(claudeBtn.getAttribute("aria-pressed")).toBe("true");
    expect(document.querySelector('[data-heatmap-source="claude"]')).toBeTruthy();
    const claudeColor = data.rhythm!.heatmapSources.find((s) => s.slug === "claude")!.color;
    const filledCells = [...document.querySelectorAll(`.wc-heatmap-svg rect[fill="${claudeColor}"]`)];
    expect(filledCells).toHaveLength(2);

    // 导出矢量 SVG 同样保留第 6 名之后的 >=3% 来源（不截断为 5 个）且 XML 合法
    data.rhythm!.sourceMode = true;
    const svg = renderWrappedCardSvg(data, "rhythm", "wrapped-midnight");
    const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
    expect(doc.querySelector("parsererror")).toBeNull();
    expect(svg).toContain("Claude Code");
    expect(svg).not.toContain("DeepSeek Harness");
  });
});
