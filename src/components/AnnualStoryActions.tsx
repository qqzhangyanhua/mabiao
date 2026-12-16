import { useState } from "react";
import { t, useI18n } from "../i18n/index";
import type { ReportAnnualReview } from "../types";
import { Button } from "./ui/Button";

export function AnnualStoryActions({
  review,
  card,
  disabled,
  onOpenDay,
}: {
  review: ReportAnnualReview;
  card: "annual_review" | "annual_moments";
  disabled: boolean;
  onOpenDay?: (date: string) => void;
}) {
  const { locale } = useI18n();
  const [guess, setGuess] = useState(0);
  const [revealed, setRevealed] = useState(false);
  if (card === "annual_moments") {
    if (!onOpenDay || !review.highlights?.length) return null;
    return (
      <div className="report-annual-actions">
        {review.highlights.map(({ date }) => (
          <Button key={date} disabled={disabled} onClick={() => onOpenDay(date)}>
            {t("打开 {date} 工作时间线", { date })}
          </Button>
        ))}
      </div>
    );
  }
  const answer = review.quiz_month;
  if (!answer) return null;
  const month = (n: number) =>
    new Date(2020, n - 1, 1).toLocaleDateString(locale, { month: "short" });
  return (
    <div className="report-annual-actions">
      <label>
        {t("哪个月活跃天数最多？")}
        <select
          value={guess}
          disabled={disabled || revealed}
          onChange={(event) => setGuess(Number(event.target.value))}
        >
          <option value={0}>—</option>
          {review.monthly_models?.map((_, index) => (
            <option key={index} value={index + 1}>
              {month(index + 1)}
            </option>
          ))}
        </select>
      </label>
      {revealed ? (
        <strong>
          {guess === answer ? t("答对了") : t("正确答案")} · {month(answer)}
        </strong>
      ) : (
        <Button disabled={disabled} onClick={() => setRevealed(true)}>
          {t("揭晓答案")}
        </Button>
      )}
    </div>
  );
}
