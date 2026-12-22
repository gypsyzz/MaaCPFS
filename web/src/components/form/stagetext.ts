// The words of the stage field (DESIGN 6.4): the text beside a suggested code and the note under the field.

import {L, formatTime, lang, t, weekdayName} from "../../lib/i18n.svelte";

function daysText(days: number[] | undefined): string {
  return (days || []).map(weekdayName).join(lang() === "zh" ? "、" : ", ");
}

function reasonText(reason: string, minimum: string): string {
  return t(`stages.reason.${reason}`, {version: minimum || ""});
}

// The text next to a suggested stage code: event name, or the permanent stage's label (its tip when the label is
// only the code), plus when it opens if it is not open now.
export function stageText(entry: any): string {
  if (entry.kind === "event") {
    if (entry.usable === false) return [entry.event, t("stages.unusable", {reason: reasonText(entry.reason, entry.minimum_required)})].filter(Boolean).join(" · ");
    return entry.open ? entry.event : [entry.event, t("stages.opens_at", {time: formatTime(entry.start)})].filter(Boolean).join(" · ");
  }
  const label = L(entry.label, entry.value);
  const base = label !== entry.value ? label : L(entry.tip);
  return entry.open ? base : [base, t("stages.open_days", {days: daysText(entry.days)})].filter(Boolean).join(" · ");
}

export function noteText(value: string, note: any): string {
  if (note.kind === "closed_today") return t("stages.note.closed_today", {stage: value, days: daysText(note.days)});
  if (note.kind === "not_started") return t("stages.note.not_started", {stage: value, time: formatTime(note.start)});
  if (note.kind === "unusable") return t("stages.note.unusable", {stage: value, reason: reasonText(note.reason, note.minimum)});
  return t("stages.note.event_ended", {stage: value});
}
