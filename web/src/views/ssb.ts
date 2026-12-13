import { api } from "../api";
import { type LineSeries, lineChart } from "../charts";
import { fmt, h, infoTip, notes, s, todayIso } from "../dom";
import { makeSortable } from "../sortable";
import {
	announcedOpen,
	MARGIN,
	monthLong,
	pp,
	type Suggestion,
	showOpenIssue,
	suggest,
	suggestMode,
} from "../ssbSwitch";
import type {
	SsbCompareRow,
	SsbIssue,
	SsbPortfolioCurve,
	SsbProjection,
	SsbRange,
} from "../types";

function tile(label: string, value: string, sub?: string) {
	return h(
		"div",
		{ class: "tile" },
		h("div", { class: "tile-label" }, label),
		h("div", { class: "tile-value" }, value),
		sub ? h("div", { class: "tile-sub" }, sub) : null,
	);
}

const CONFIDENCE: Record<SsbRange["confidence"], string> = {
	low: "Low confidence",
	medium: "Medium confidence",
	high: "High confidence",
};

const span = (lo: number | undefined, hi: number | undefined) =>
	lo === undefined || hi === undefined || lo.toFixed(2) === hi.toFixed(2)
		? ""
		: `${lo.toFixed(2)}–${hi.toFixed(2)}%`;

function issueName(i: SsbIssue) {
	return `${monthLong(i.issue_month)} SSB${i.issue_code ? ` (${i.issue_code})` : ""}`;
}

function yieldsCard(p: SsbProjection) {
	const yieldTile = (label: string, i: number) => {
		const r = p.range;
		const sub = r
			? [
					`So far ${fmt.pct(p.month_to_date_yields[i] ?? Number.NaN)}`,
					span(r.yields_low[i], r.yields_high[i]),
				]
					.filter(Boolean)
					.join(" · ")
			: undefined;
		return tile(label, fmt.pct(p.average_yields[i] ?? Number.NaN), sub);
	};
	return h(
		"section",
		{ class: "card" },
		h(
			"h2",
			{},
			p.range
				? `SGS yields — expected ${monthLong(p.reference_month)} average`
				: `SGS yields — ${monthLong(p.reference_month)} average`,
		),
		p.range
			? h(
					"p",
					{ class: "muted small" },
					`Days already published use their actual yields; the ${p.range.remaining_days} business days left are assumed to start from the latest yield.`,
				)
			: null,
		h(
			"div",
			{ class: "tiles compact" },
			yieldTile("1-year", 0),
			yieldTile("2-year", 1),
			yieldTile("5-year", 2),
			yieldTile("10-year", 3),
		),
		h(
			"details",
			{ class: "table-view" },
			h("summary", {}, `Daily yields (${p.days_of_data} days)`),
			h(
				"div",
				{ class: "table-scroll" },
				makeSortable(
					h(
						"table",
						{ class: "data" },
						h(
							"thead",
							{},
							h(
								"tr",
								{},
								h("th", {}, "Date"),
								h("th", { class: "num" }, "1-year"),
								h("th", { class: "num" }, "2-year"),
								h("th", { class: "num" }, "5-year"),
								h("th", { class: "num" }, "10-year"),
							),
						),
						h(
							"tbody",
							{},
							[...p.daily]
								.reverse()
								.map((d) =>
									h(
										"tr",
										{},
										h("td", {}, fmt.date(d.date)),
										h("td", { class: "num" }, fmt.pct(d.y1)),
										h("td", { class: "num" }, fmt.pct(d.y2)),
										h("td", { class: "num" }, fmt.pct(d.y5)),
										h("td", { class: "num" }, fmt.pct(d.y10)),
									),
								),
						),
					),
					"ssb-daily",
				),
			),
		),
	);
}

/**
 * Average yearly return by years held: the new issue, the current one, and the SSBs you
 * hold kept that many more years from the new issue's date (face-weighted, from the API).
 */
function curveCard(p: SsbProjection, mine: SsbPortfolioCurve | null) {
	const years = Array.from({ length: 10 }, (_, i) => i + 1);
	const at = (xs: number[]) => years.map((y) => xs[y - 1] ?? null);
	const next = monthLong(p.projected.issue_month);
	const prev = p.latest_announced;
	const r = p.already_announced ? null : p.range;
	const own = new Map((mine?.points ?? []).map((pt) => [pt.years, pt]));
	const series: LineSeries[] = [
		{
			key: "ssb_next",
			label: p.already_announced ? `${next} SSB` : `${next} SSB (projected)`,
			values: at(p.projected.average_returns),
			dashed: !p.already_announced,
			note: r
				? (i) => {
						const likely = span(
							r.average_returns_low[i],
							r.average_returns_high[i],
						);
						return likely ? `Likely ${likely}` : undefined;
					}
				: undefined,
		},
	];
	if (prev)
		series.push({
			key: "ssb_now",
			label: `${monthLong(prev.issue_month)} SSB`,
			values: at(prev.average_returns),
		});
	if (own.size > 0)
		series.push({
			key: "ssb_mine",
			label: "Your SSBs",
			values: years.map((y) => own.get(y)?.yield ?? null),
			// Only where some bonds mature sooner; the text above the chart says the rest.
			note: (i) => {
				const pt = own.get(i + 1);
				if (!pt || pt.to_maturity <= 0) return undefined;
				return pt.to_maturity >= pt.face - 0.5
					? "All held to maturity"
					: `${fmt.money0(pt.to_maturity)} of ${fmt.money0(pt.face)} held to maturity`;
			},
		});
	return h(
		"section",
		{ class: "card" },
		h(
			"h2",
			{ class: "with-info" },
			"Yield by years held",
			infoTip(
				"About this chart",
				notes([
					["Each line", "The average yearly return if held for 1 to 10 years."],
					own.size > 0 && [
						"Your SSBs",
						`What the SSBs you hold earn from the ${next} issue date if kept that many more years, weighted by amount. A bond that matures sooner counts only to its maturity. The line ends once every bond is held to maturity, at their yield to maturity.`,
					],
					r && ["Shaded band", "The projection's likely range."],
				]),
			),
		),
		lineChart({
			categories: years.map(String),
			series,
			band: r
				? { low: r.average_returns_low, high: r.average_returns_high }
				: undefined,
			format: (n) => fmt.pct(n),
			axisFormat: (n) => `${n.toFixed(2)}%`,
			title: (i) => `Held ${i + 1} year${i === 0 ? "" : "s"}`,
			label: "Average yearly return by years held",
		}),
	);
}

function suggestionCell(s: Suggestion, openName: string, projName: string) {
	const [label, cls, sub] =
		s.action === "keep"
			? ["Keep", "sug-keep", s.why]
			: s.action === "open"
				? [`Switch to ${openName}`, "sug-open", `${pp(s.gain)} a year`]
				: [
						`Switch to ${projName}`,
						"sug-proj",
						`at least ${pp(s.gain)} a year`,
					];
	return h(
		"td",
		{},
		h("span", { class: `badge ${cls}` }, label),
		h("div", { class: "muted small" }, sub),
	);
}

/**
 * Keep or switch, for each held SSB. Both yields cover the same dates: from the new
 * issue's date to the held bond's maturity.
 */
function holdingsCard(
	p: SsbProjection,
	rows: SsbCompareRow[],
	prevOpen: boolean,
) {
	if (rows.length === 0) return null;
	const prev = p.latest_announced;
	const showOpen = showOpenIssue(p, rows, prevOpen);
	const diff = (r: SsbCompareRow) => r.projected.switch - r.projected.keep;
	const openName = prev ? monthLong(prev.issue_month) : "";
	const projName = monthLong(p.projected.issue_month);
	return h(
		"section",
		{ class: "card" },
		h(
			"h2",
			{ class: "with-info" },
			"Keep or switch your SSBs",
			infoTip(
				"How keep and switch compare",
				notes([
					[
						"Period",
						`Both yields cover the same dates: from the ${projName} issue date to your bond's maturity.`,
					],
					[
						"Keep",
						"Your bond's yield on its payments from then on, against what redeeming it would pay (principal plus accrued interest).",
					],
					[
						"Switch",
						"Redeem, buy the new bond with that money, and redeem it when your bond would have matured.",
					],
					[
						"Figure under",
						"The difference from keeping. Positive means switching earns more.",
					],
					[
						"Suggested",
						`Only when switching gains more than ${MARGIN.toFixed(2)}% a year. For the projected issue, only if that still holds at the bottom of its likely range.`,
					],
					[
						"Left out",
						"The $2 redemption fee, and the day or so between the new bond's issue and your redemption payout.",
					],
				]),
			),
		),
		h(
			"div",
			{ class: "table-scroll" },
			makeSortable(
				h(
					"table",
					{ class: "data" },
					h(
						"thead",
						{},
						h(
							"tr",
							{},
							h("th", {}, "Your bond"),
							h("th", { class: "num" }, "Years left"),
							h("th", { class: "num" }, "Keep"),
							showOpen && prev
								? h(
										"th",
										{ class: "num" },
										`Switch to ${monthLong(prev.issue_month)}`,
									)
								: null,
							h(
								"th",
								{ class: "num" },
								`Switch to ${monthLong(p.projected.issue_month)} (proj.)`,
							),
							h("th", {}, "Suggestion"),
						),
					),
					h(
						"tbody",
						{},
						rows.map((r) => {
							const lo = r.projected_low;
							const hi = r.projected_high;
							return h(
								"tr",
								{},
								h(
									"td",
									{},
									h("span", { class: "code" }, r.issue_code),
									r.note
										? h("span", { class: "muted small" }, ` ${r.note}`)
										: null,
								),
								h("td", { class: "num" }, r.projected.years.toFixed(1)),
								h("td", { class: "num" }, fmt.pct(r.projected.keep)),
								showOpen
									? h(
											"td",
											{ class: "num" },
											r.open ? fmt.pct(r.open.switch) : "—",
											r.open
												? h(
														"div",
														{ class: "muted small" },
														pp(r.open.switch - r.open.keep),
													)
												: null,
										)
									: null,
								h(
									"td",
									{ class: "num" },
									fmt.pct(r.projected.switch),
									h("div", { class: "small" }, pp(diff(r))),
									lo !== null && hi !== null
										? h(
												"div",
												{ class: "muted small" },
												`${pp(lo - r.projected.keep)} to ${pp(hi - r.projected.keep)}`,
											)
										: null,
								),
								suggestionCell(
									suggest(r, showOpen, suggestMode(p)),
									openName,
									projName,
								),
							);
						}),
					),
				),
				"ssb-keep",
			),
		),
	);
}

function projectionCallout(p: SsbProjection, label: string) {
	const r = p.range;
	const announce = p.projected.announce_date
		? fmt.date(p.projected.announce_date)
		: "the start of next month";
	const lead =
		r?.confidence === "low"
			? "Early in the month — treat this as a rough guide. "
			: r?.confidence === "medium"
				? "Most of the month is in, but the rates can still move a little. "
				: "Nearly final. ";
	return h(
		"div",
		{ class: "callout" },
		h(
			"div",
			{ class: "callout-head" },
			h("strong", {}, `Projection for the ${label}`),
			r
				? h(
						"span",
						{ class: `badge conf-${r.confidence}` },
						CONFIDENCE[r.confidence],
					)
				: null,
		),
		h(
			"div",
			{ class: "callout-ring" },
			dataRing(p.days_of_data, p.days_in_month),
			h(
				"p",
				{},
				lead,
				`${p.days_of_data} of ${p.days_in_month} business days of ${monthLong(p.reference_month)} SGS yields are in. Ranges show where the rates will likely (about 9 times in 10) end up once the month is complete. MAS should announce the actual rates around ${announce}.`,
			),
		),
	);
}

/** A ring filled by the share of the month's business days with published yields. */
function dataRing(days: number, total: number): HTMLElement {
	const radius = 26;
	const length = 2 * Math.PI * radius;
	const share = total > 0 ? Math.min(Math.max(days / total, 0), 1) : 0;
	return h(
		"div",
		{
			class: "ring",
			role: "meter",
			"aria-label": "Share of the month's yields published",
			"aria-valuemin": 0,
			"aria-valuemax": total,
			"aria-valuenow": days,
		},
		s(
			"svg",
			{ viewBox: "0 0 64 64", "aria-hidden": "true" },
			s("circle", { class: "ring-track", cx: 32, cy: 32, r: radius }),
			s("circle", {
				class: "ring-fill",
				cx: 32,
				cy: 32,
				r: radius,
				"stroke-dasharray": `${share * length} ${length}`,
				transform: "rotate(-90 32 32)",
			}),
		),
		h(
			"div",
			{ class: "ring-label" },
			h("strong", {}, String(days)),
			h("span", { class: "muted" }, `of ${total}`),
		),
	);
}

export async function ssbView(root: HTMLElement): Promise<void> {
	const [p, compare, curve] = await Promise.all([
		api.ssbProjection(),
		api.ssbCompare(),
		// The chart still shows the issue curves if this fails.
		api.ssbPortfolioCurve().catch(() => null),
	]);
	const prev = p.latest_announced;
	const today = todayIso();
	const prevOpen = announcedOpen(p, today);
	const avg10 = p.projected.average_returns[9] ?? Number.NaN;
	const prevAvg10 = prev?.average_returns[9];
	const label = issueName(p.projected);
	const r10 = p.range
		? span(p.range.average_returns_low[9], p.range.average_returns_high[9])
		: "";

	root.replaceChildren(
		h(
			"div",
			{ class: "page-head" },
			h("h1", {}, "Next SSB"),
			h("span", { class: "muted" }, `MAS data to ${fmt.date(p.latest_data)}`),
		),
		p.already_announced
			? h(
					"div",
					{ class: "callout" },
					`MAS has announced the ${label}; these are its published rates. A projection for the following month starts once next month's yields come in.`,
				)
			: projectionCallout(p, label),
		prevOpen && prev
			? h(
					"div",
					{ class: "callout accent" },
					h("strong", {}, `${issueName(prev)} is open now`),
					` — applications close ${fmt.date(prev.last_day_to_apply ?? "")}. 10-year average ${fmt.pct(prev.average_returns[9] ?? Number.NaN)}${
						Number.isFinite(avg10)
							? `, versus ${fmt.pct(avg10)} projected for ${monthLong(p.projected.issue_month)}.`
							: "."
					}`,
				)
			: "",
		h(
			"div",
			{ class: "tiles" },
			tile(
				"10-year average return",
				fmt.pct(avg10),
				p.range
					? [r10 && `Range ${r10}`, CONFIDENCE[p.range.confidence]]
							.filter(Boolean)
							.join(" · ")
					: "Announced by MAS",
			),
			tile(
				"Year 1 rate",
				fmt.pct(p.projected.coupons[0] ?? Number.NaN),
				p.range
					? span(p.range.coupons_low[0], p.range.coupons_high[0]) || undefined
					: undefined,
			),
			tile(
				"Year 10 rate",
				fmt.pct(p.projected.coupons[9] ?? Number.NaN),
				p.range
					? span(p.range.coupons_low[9], p.range.coupons_high[9]) || undefined
					: undefined,
			),
			prev && prevAvg10 !== undefined
				? tile(
						`vs ${monthLong(prev.issue_month)} SSB`,
						pp(avg10 - prevAvg10),
						`10-year average ${fmt.pct(prevAvg10)}`,
					)
				: null,
		),
		curveCard(p, curve),
		holdingsCard(p, compare, prevOpen) ?? "",
		yieldsCard(p),
		h(
			"p",
			{ class: "muted small footnote with-info" },
			"How the projection is worked out",
			infoTip(
				"How the projection is worked out",
				notes([
					[
						"Inputs",
						"MAS sets each SSB from the average 1, 2, 5 and 10-year SGS yields of the month before last.",
					],
					[
						"Curve",
						"Following MAS's technical specifications, those yields are joined into a curve by a Hermite spline.",
					],
					[
						"Rates",
						"Each year's rate is set so that holding the bond for any number of years earns the SGS yield for that period.",
					],
					[
						"Step-up",
						"If that would make a rate step down, the early rates are lowered just enough to keep them stepping up.",
					],
					[
						"Tested",
						"Against all 135 issues from Oct 2015 to Dec 2026: 98.6% of MAS's yearly rates matched exactly, and the rest were off by 0.01%.",
					],
					["Data", "MAS statistics API."],
					["Not advice", "For information only, not financial advice."],
				]),
			),
		),
	);
}
