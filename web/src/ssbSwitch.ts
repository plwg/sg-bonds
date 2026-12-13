/** The keep-or-switch rule for held SSBs, shared by the SSB page and the dashboard. */
import type { SsbCompareRow, SsbProjection } from "./types";

/** "2026-12" → "Dec 2026". */
export const monthLong = (ym: string) =>
	new Date(`${ym}-01T00:00:00`).toLocaleDateString("en-SG", {
		month: "short",
		year: "numeric",
	});

/** Signed percentage, e.g. "+0.12%". */
export const pp = (n: number) =>
	`${n >= 0 ? "+" : "−"}${Math.abs(n).toFixed(2)}%`;

/** Smallest yearly gain worth switching for (covers the fee and a cash gap). */
export const MARGIN = 0.05;

/** Why a "keep" may still turn into a switch once the projection firms up. */
export const MAY_PAY = "a switch may pay if the projection holds";

export type Suggestion =
	| { action: "keep"; why: string }
	| { action: "open"; gain: number }
	| { action: "projected"; gain: number };

export function suggest(
	r: SsbCompareRow,
	showOpen: boolean,
	mode: "range" | "final",
): Suggestion {
	const openGain = showOpen && r.open ? r.open.switch - r.open.keep : -Infinity;
	const projBest = r.projected.switch - r.projected.keep;
	// Judge the projection by the bottom of its likely range while it can still move.
	const projSafe =
		mode === "range" && r.projected_low !== null
			? r.projected_low - r.projected.keep
			: projBest;
	if (projSafe > MARGIN && projSafe > openGain) {
		return { action: "projected", gain: projSafe };
	}
	if (openGain > MARGIN) return { action: "open", gain: openGain };
	if (projBest > MARGIN) {
		return { action: "keep", why: MAY_PAY };
	}
	const best = Math.max(openGain, projBest);
	return {
		action: "keep",
		why:
			best < 0
				? `switching loses ${Math.abs(best).toFixed(2)}% a year`
				: "gain too small to switch",
	};
}

/** Whether the latest announced issue is still taking applications on `today`. */
export const announcedOpen = (p: SsbProjection, today: string): boolean =>
	!!p.latest_announced?.last_day_to_apply &&
	p.latest_announced.last_day_to_apply >= today;

/** Whether the open issue is a switch option for these rows. */
export const showOpenIssue = (
	p: SsbProjection,
	rows: SsbCompareRow[],
	prevOpen: boolean,
): boolean => prevOpen && !!p.latest_announced && rows.some((r) => r.open);

/** Judge by the range while the projection can still move; else by the figure. */
export const suggestMode = (p: SsbProjection): "range" | "final" =>
	p.range ? "range" : "final";
