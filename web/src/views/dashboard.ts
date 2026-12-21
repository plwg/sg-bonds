import { api } from "../api";
import { shareBar, stackedBars } from "../charts";
import { fmt, h, infoTip, notes, onAsync, todayIso } from "../dom";
import { keyDatesReminder } from "../keyDates";
import { sampleButton } from "../sample";
import { makeSortable } from "../sortable";
import {
	announcedOpen,
	MAY_PAY,
	monthLong,
	pp,
	showOpenIssue,
	suggest,
	suggestMode,
} from "../ssbSwitch";
import {
	FUNDING_LABEL,
	type Funding,
	KIND_LABEL,
	KINDS,
	type Kind,
	type MonthFlow,
	type SsbCompareRow,
	type SsbProjection,
	type Summary,
} from "../types";
import { openHoldingForm } from "./holdings";

function tile(label: string, value: string, sub?: string) {
	return h(
		"div",
		{ class: "tile" },
		h("div", { class: "tile-label" }, label),
		h("div", { class: "tile-value" }, value),
		sub ? h("div", { class: "tile-sub" }, sub) : null,
	);
}

function card(title: string | HTMLElement, ...body: (HTMLElement | null)[]) {
	return h(
		"section",
		{ class: "card" },
		typeof title === "string" ? h("h2", {}, title) : title,
		...body,
	);
}

const kindSeries = (pick: (k: Kind) => number[]) =>
	KINDS.map((k) => ({ key: k, label: KIND_LABEL[k], values: pick(k) }));

function cashflowCard(months: MonthFlow[]) {
	let interestOnly = false;
	const host = h("div");
	const note = h("p", { class: "muted small" });
	const draw = () => {
		note.textContent = interestOnly
			? "Coupons and T-bill discount only, by month of payment."
			: "Interest and principal returned, by month of payment.";
		host.replaceChildren(
			stackedBars({
				label: interestOnly
					? "Monthly interest for the next 24 months"
					: "Monthly cashflows for the next 24 months",
				categories: months.map((m) => fmt.month(m.month)),
				series: kindSeries((k) =>
					months.map((m) => (interestOnly ? m[`${k}_interest`] : m[k])),
				),
				format: fmt.money,
				axisFormat: fmt.compact,
			}),
		);
	};
	const toggle = (label: string, value: boolean) =>
		h(
			"button",
			{
				class: "seg",
				"aria-pressed": String(interestOnly === value),
				onclick: (e: Event) => {
					interestOnly = value;
					for (const b of (e.currentTarget as HTMLElement).parentElement
						?.children ?? [])
						b.setAttribute("aria-pressed", String(b === e.currentTarget));
					draw();
				},
			},
			label,
		);
	draw();
	return h(
		"section",
		{ class: "card" },
		h(
			"div",
			{ class: "card-head" },
			h("h2", {}, "Cashflows — next 24 months"),
			h(
				"div",
				{ class: "segmented", role: "group", "aria-label": "Cashflow view" },
				toggle("All flows", false),
				toggle("Interest only", true),
			),
		),
		note,
		host,
	);
}

/** "A", "A and B", "A, B and C". */
const listOf = (items: string[]) =>
	items.length <= 1
		? (items[0] ?? "")
		: `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;

type BondGain = { code: string; gain: number };

const gains = (bonds: BondGain[], atLeast = false) =>
	listOf(
		bonds.map(
			(b) => `${b.code} (${atLeast ? "at least " : ""}${pp(b.gain)} a year)`,
		),
	);

/**
 * A callout when switching a held SSB into the open or next issue is expected to pay,
 * by the same rule as the "Keep or switch" table on the SSB page. Null when none do.
 */
function ssbSwitchNotice(
	p: SsbProjection,
	rows: SsbCompareRow[],
	today: string,
): HTMLElement | null {
	const prev = p.latest_announced;
	const showOpen = showOpenIssue(p, rows, announcedOpen(p, today));
	const mode = suggestMode(p);
	const toOpen: BondGain[] = [];
	const toProj: BondGain[] = [];
	const maybe: BondGain[] = [];
	for (const r of rows) {
		const s = suggest(r, showOpen, mode);
		const code = r.issue_code;
		if (s.action === "open") toOpen.push({ code, gain: s.gain });
		else if (s.action === "projected") toProj.push({ code, gain: s.gain });
		else if (s.why === MAY_PAY)
			maybe.push({ code, gain: r.projected.switch - r.projected.keep });
	}

	const proj = p.projected;
	const projName = `${monthLong(proj.issue_month)} SSB`;
	const projWhen = p.already_announced
		? proj.last_day_to_apply
			? ` Applications close ${fmt.date(proj.last_day_to_apply)}.`
			: ""
		: proj.announce_date
			? ` MAS should confirm the rates around ${fmt.date(proj.announce_date)}.`
			: "";
	const more = h("a", { href: "#/ssb", class: "more" }, "See the details →");

	if (toOpen.length === 0 && toProj.length === 0) {
		if (maybe.length === 0) return null;
		return h(
			"div",
			{ class: "callout" },
			h("strong", {}, `It may soon pay to switch to the ${projName}`),
			h(
				"p",
				{},
				`If the projection holds, switching ${gains(maybe)} would earn more. It isn't certain yet: at the low end of the likely range the gain is too small.${projWhen}`,
			),
			more,
		);
	}

	const targets: string[] = [];
	const lines: HTMLElement[] = [];
	if (toOpen.length > 0 && prev) {
		const name = `${monthLong(prev.issue_month)} SSB`;
		targets.push(`the ${name} (open now)`);
		const close = prev.last_day_to_apply
			? ` Applications close ${fmt.date(prev.last_day_to_apply)}.`
			: "";
		lines.push(h("p", {}, `Switch ${gains(toOpen)} to the ${name}.${close}`));
	}
	if (toProj.length > 0) {
		const range = mode === "range";
		targets.push(`the ${projName}`);
		lines.push(
			h(
				"p",
				{},
				`Switch ${gains(toProj, range)} to the ${projName}${range ? ", even at the low end of its projected rates" : ""}.${projWhen}`,
			),
		);
	}
	if (maybe.length > 0) {
		lines.push(
			h(
				"p",
				{ class: "muted" },
				`${listOf(maybe.map((b) => b.code))} may also gain if the projection holds.`,
			),
		);
	}
	return h(
		"div",
		{ class: "callout accent" },
		h("strong", {}, `Switching may pay: ${listOf(targets)}`),
		...lines,
		more,
	);
}

/** Never rejects: any failure (MAS down, bad data) just means no notice. */
async function loadSsbNotice(): Promise<HTMLElement | null> {
	try {
		const [p, rows] = await Promise.all([
			api.ssbProjection(),
			api.ssbCompare(),
		]);
		return ssbSwitchNotice(p, rows, todayIso());
	} catch {
		return null;
	}
}

/** "+$4,265" and its share of `base` beneath, the pair in brackets when it can't be realised. */
function moveCell(n: number, base: number, paper = false) {
	const wrap = (t: string) => (paper ? `(${t})` : t);
	return h(
		"td",
		{ class: "num" },
		wrap(fmt.signed0(n)),
		h(
			"div",
			{ class: "muted small" },
			wrap(fmt.signedPct(base ? n / base : Number.NaN)),
		),
	);
}

/**
 * The holdings against interest rates, by type and in total: value now, value on the latest
 * SGS curve (NPV, filled in when MAS's yields arrive, so the page never waits on MAS),
 * Macaulay duration, and the value change if every yield rose / fell 1 point. An SSB's gain
 * when yields fall is in brackets: it can't be sold, so the gain comes only as higher
 * coupons by holding it, and a rise costs it nothing since it can be redeemed at par.
 */
function ratesCard(s: Summary): HTMLElement {
	const held = s.by_kind.filter((b) => b.count > 0);
	const npvCells = new Map<string, HTMLElement>();
	const npvCell = (key: string) => {
		const td = h("td", { class: "num" }, "…");
		npvCells.set(key, td);
		return td;
	};
	const ssbDown = held.find((b) => b.key === "ssb")?.rate_down ?? 0;
	const rows = held.map((b) =>
		h(
			"tr",
			{},
			h("td", {}, KIND_LABEL[b.key as Kind]),
			h("td", { class: "num" }, fmt.money0(b.value)),
			npvCell(b.key),
			h("td", { class: "num" }, fmt.years(b.duration)),
			moveCell(b.rate_up, b.value),
			moveCell(b.rate_down, b.value, b.key === "ssb"),
		),
	);
	const totalDown = h(
		"td",
		{ class: "num" },
		fmt.signed0(s.rate_down - ssbDown),
		Math.abs(ssbDown) >= 0.5 ? ` (${fmt.signed0(ssbDown)})` : null,
		h(
			"div",
			{ class: "muted small" },
			fmt.signedPct(
				s.total_value ? (s.rate_down - ssbDown) / s.total_value : Number.NaN,
			),
			Math.abs(ssbDown) >= 0.5
				? ` (${fmt.signedPct(s.total_value ? ssbDown / s.total_value : Number.NaN)})`
				: null,
		),
	);
	const curve = h("span", {}, "the latest SGS yields");
	const placed = h("span", {});
	api.npv().then(
		(r) => {
			const byKind = new Map<string, { value: number; npv: number }>();
			for (const x of r.holdings) {
				const e = byKind.get(x.kind) ?? { value: 0, npv: 0 };
				e.value += x.value;
				e.npv += x.npv;
				byKind.set(x.kind, e);
			}
			byKind.set("total", { value: r.value, npv: r.npv });
			for (const [key, td] of npvCells) {
				const e = byKind.get(key);
				td.replaceChildren(
					e ? fmt.money0(e.npv) : "—",
					e
						? h(
								"div",
								{ class: "muted small" },
								`${fmt.signed0(e.npv - e.value)} vs now`,
							)
						: "",
				);
			}
			const first = r.curve[0];
			const last = r.curve.at(-1);
			if (first && last) {
				const yrs = (n: number) => {
					const v = Number(n.toFixed(1));
					return `${v} year${v === 1 ? "" : "s"}`;
				};
				curve.textContent = `SGS yields of ${fmt.date(r.curve_date)}, from ${fmt.pct(first.yield_pct)} at ${yrs(first.years)} to ${fmt.pct(last.yield_pct)} at ${yrs(last.years)}`;
				placed.textContent = last.issue_code
					? ` Each benchmark sits at the years its bond has left: MAS's ${last.tenor}-year benchmark, ${last.issue_code}, has ${yrs(last.years)}.`
					: "";
			}
		},
		() => {
			for (const td of npvCells.values()) td.textContent = "—";
			curve.textContent =
				"the latest SGS yields (unavailable from MAS just now)";
		},
	);
	const columnNotes = notes([
		[
			"NPV",
			[
				"The coupons and principal still to come, discounted on ",
				curve,
				".",
				placed,
				" The yields are joined into a curve the way MAS sets SSB rates.",
			],
		],
		[
			"Duration",
			"The average time until those payments, weighted by their value (Macaulay duration).",
		],
		[
			"Rates ±1 point",
			"How much the value would change if every yield moved up or down by 1 percentage point.",
		],
		[
			"(Brackets)",
			"SSB gains you can't realise. SSBs can't be sold: if yields fall, you get the benefit only as higher coupons by holding on. If yields rise, you lose nothing, because you can redeem at par.",
		],
	]);
	return card(
		h(
			"h2",
			{ class: "with-info" },
			"Interest rates",
			infoTip("What these columns mean", columnNotes),
		),
		h(
			"div",
			{ class: "table-scroll" },
			h(
				"table",
				{ class: "data rates-table" },
				h(
					"thead",
					{},
					h(
						"tr",
						{},
						h("th", {}, "Type"),
						h("th", { class: "num" }, "Value now"),
						h("th", { class: "num" }, "NPV at SGS curve"),
						h("th", { class: "num" }, "Duration"),
						h("th", { class: "num" }, "Rates +1 point"),
						h("th", { class: "num" }, "Rates −1 point"),
					),
				),
				h("tbody", {}, rows),
				h(
					"tfoot",
					{},
					h(
						"tr",
						{},
						h("td", {}, "Total"),
						h("td", { class: "num" }, fmt.money0(s.total_value)),
						npvCell("total"),
						h("td", { class: "num" }, fmt.years(s.duration)),
						moveCell(s.rate_up, s.total_value),
						totalDown,
					),
				),
			),
		),
	);
}

export async function dashboardView(root: HTMLElement): Promise<void> {
	// Started now but not awaited, so the SSB check never holds up or breaks the page.
	const ssbNotice = loadSsbNotice();
	const calendar = api.calendar(60).catch(() => null);
	const [s, upcoming] = await Promise.all([api.summary(24), api.cashflows()]);

	if (s.holdings === 0) {
		root.replaceChildren(
			h("div", { class: "page-head" }, h("h1", {}, "Portfolio")),
			h(
				"div",
				{ class: "empty-state big" },
				h("h2", {}, "Track your Singapore Government Securities"),
				h(
					"p",
					{},
					"Add T-bills, Savings Bonds and SGS bonds to see your value, yield, maturity ladder and upcoming payments in one place.",
				),
				h(
					"button",
					{
						class: "btn primary",
						onclick: () =>
							openHoldingForm(
								null,
								onAsync(() => dashboardView(root)),
							),
					},
					"+ Add your first holding",
				),
				h("p", { class: "sample-offer" }, "Not ready yet? ", sampleButton()),
			),
		);
		return;
	}

	const gain = s.total_value - s.total_cost;
	const ssbPct = Math.min((s.ssb_held / s.ssb_limit) * 100, 100);

	// Group upcoming payments by date + holding.
	const nextPayments = new Map<
		string,
		{
			date: string;
			code: string;
			kind: Kind;
			interest: number;
			principal: number;
		}
	>();
	for (const f of upcoming) {
		const key = `${f.date}|${f.holding_id}`;
		const e = nextPayments.get(key) ?? {
			date: f.date,
			code: f.issue_code,
			kind: f.kind,
			interest: 0,
			principal: 0,
		};
		e[f.flow_type] += f.amount;
		nextPayments.set(key, e);
	}
	const next = [...nextPayments.values()].slice(0, 6);

	const kindBucket = (k: Kind) => s.by_kind.find((b) => b.key === k);

	// Swapped for the notice when the SSB check comes back; stays empty otherwise.
	const noticeSlot = document.createComment("ssb-switch-notice");
	void ssbNotice.then((el) => {
		if (el) noticeSlot.replaceWith(el);
	});
	// What's due this week from the Key dates tab, filled in when it arrives, like the SSB notice.
	const reminderSlot = document.createComment("key-dates-reminder");
	void calendar.then((cal) => {
		const reminder = cal && keyDatesReminder(cal, "#/dates");
		if (reminder) reminderSlot.replaceWith(reminder);
	});

	root.replaceChildren(
		h(
			"div",
			{ class: "page-head" },
			h("h1", {}, "Portfolio"),
			h("span", { class: "muted" }, `As of ${fmt.date(s.as_of)}`),
		),
		reminderSlot,
		noticeSlot,
		h(
			"div",
			{ class: "tiles" },
			tile(
				"Current value",
				fmt.money0(s.total_value),
				`${gain >= 0 ? "+" : "−"}${fmt.money0(Math.abs(gain))} vs cost`,
			),
			tile(
				"Face value",
				fmt.money0(s.total_face),
				`${s.active} active holdings`,
			),
			tile(
				"Yield to maturity",
				fmt.pct(s.weighted_ytm),
				`On remaining payments · ${fmt.pct(s.weighted_yield)} at purchase`,
			),
			tile(
				"Income next 12 months",
				fmt.money0(s.income_next_12m),
				"Coupons + T-bill discount",
			),
			tile(
				"Accrued interest",
				fmt.money(s.accrued_interest),
				`${fmt.money0(s.interest_received)} received to date`,
			),
			h(
				"div",
				{ class: "tile" },
				h("div", { class: "tile-label" }, "SSB allotment used"),
				h("div", { class: "tile-value" }, fmt.money0(s.ssb_held)),
				h(
					"div",
					{
						class: "meter",
						role: "meter",
						"aria-valuemin": 0,
						"aria-valuemax": s.ssb_limit,
						"aria-valuenow": s.ssb_held,
						"aria-label": "SSB allotment used",
					},
					h("span", { style: `width:${ssbPct}%` }),
				),
				h(
					"div",
					{ class: "tile-sub" },
					`${fmt.money0(s.ssb_limit - s.ssb_held)} headroom of ${fmt.money0(s.ssb_limit)} limit`,
				),
			),
		),
		ratesCard(s),
		h(
			"div",
			{ class: "grid-2" },
			card(
				"By instrument",
				shareBar(
					KINDS.map((k) => {
						const b = kindBucket(k);
						return {
							key: k,
							label: KIND_LABEL[k],
							value: b?.value ?? 0,
							detail:
								b && b.count > 0
									? `${fmt.pct(b.weighted_ytm)} · ${fmt.years(b.duration)}`
									: "—",
						};
					}),
					fmt.money0,
				),
			),
			card(
				"By funding source",
				shareBar(
					s.by_funding.map((b) => ({
						key: b.key,
						label: FUNDING_LABEL[b.key as Funding],
						value: b.value,
						detail: b.count > 0 ? fmt.pct(b.weighted_ytm) : "—",
					})),
					fmt.money0,
				),
			),
		),
		card(
			"Maturity ladder",
			h(
				"p",
				{ class: "muted small" },
				"Face value by time to maturity. SSBs can be redeemed in any month.",
			),
			stackedBars({
				label: "Face value by time to maturity",
				categories: s.maturity_ladder.map((r) => r.label),
				series: kindSeries((k) => s.maturity_ladder.map((r) => r[k])),
				format: fmt.money0,
				axisFormat: fmt.compact,
			}),
		),
		cashflowCard(s.monthly_cashflows),
		card(
			"Upcoming payments",
			next.length === 0
				? h("p", { class: "muted" }, "No upcoming payments.")
				: makeSortable(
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
									h("th", {}, "Issue"),
									h("th", { class: "num" }, "Interest"),
									h("th", { class: "num" }, "Principal"),
								),
							),
							h(
								"tbody",
								{},
								next.map((p) =>
									h(
										"tr",
										{},
										h("td", {}, fmt.date(p.date)),
										h(
											"td",
											{},
											h("span", {
												class: `swatch bg-${p.kind}`,
												"aria-hidden": "true",
											}),
											h("span", { class: "code" }, p.code),
											h(
												"span",
												{ class: "muted small" },
												` ${KIND_LABEL[p.kind]}`,
											),
										),
										h(
											"td",
											{ class: "num" },
											p.interest ? fmt.money(p.interest) : "—",
										),
										h(
											"td",
											{ class: "num" },
											p.principal ? fmt.money(p.principal) : "—",
										),
									),
								),
							),
						),
						"upcoming",
					),
			h("a", { href: "#/cashflows", class: "more" }, "All cashflows →"),
		),
	);
}
