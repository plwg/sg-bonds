import { fmt, h, infoTip, notes } from "./dom";
import type { KeyCalendar, KeyDate, KeyKind, Kind } from "./types";

/** How soon a reminder shows at the top of the page. */
const REMIND_DAYS = 7;

const KIND_OF: Record<KeyKind, Kind> = {
	ssb_open: "ssb",
	ssb_close: "ssb",
	tbill_auction: "tbill",
	sgs_auction: "sgs",
};

const DAY = 86_400_000;
const daysFrom = (today: string, iso: string) =>
	Math.round(
		(Date.parse(`${iso}T00:00:00Z`) - Date.parse(`${today}T00:00:00Z`)) / DAY,
	);

const when = (n: number) =>
	n === 0 ? "today" : n === 1 ? "tomorrow" : `in ${n} days`;

const dayDate = (iso: string) =>
	new Date(`${iso}T00:00:00`).toLocaleDateString("en-SG", {
		weekday: "short",
		day: "numeric",
		month: "short",
	});

/** "6-month T-bill auction (BS26125F)" */
const name = (k: KeyDate) =>
	k.issue_code ? `${k.title} (${k.issue_code})` : k.title;

/**
 * A callout for what needs doing within a week: an application deadline or an SSB opening,
 * and the SSB open for applications now. Null when there's nothing.
 */
export function keyDatesReminder(
	cal: KeyCalendar,
	more?: string,
): HTMLElement | null {
	const items: HTMLElement[] = [];
	const open = cal.ssb_open_now;
	if (open?.apply_by) {
		const n = daysFrom(cal.today, open.apply_by);
		items.push(
			h(
				"li",
				{},
				h("strong", {}, `${name(open).replace(" closes", "")} is open`),
				`: apply by 9pm ${dayDate(open.apply_by)} (${when(n)}).`,
			),
		);
	}
	for (const k of cal.dates) {
		if (open && k.issue_code === open.issue_code) continue;
		const at = k.apply_by ?? k.date;
		const n = daysFrom(cal.today, at);
		if (n < 0 || n > REMIND_DAYS) continue;
		const expected = k.confirmed ? "" : " (expected)";
		items.push(
			k.kind === "ssb_open"
				? h(
						"li",
						{},
						h("strong", {}, name(k)),
						` ${dayDate(k.date)} (${when(n)})${expected}.`,
					)
				: h(
						"li",
						{},
						h("strong", {}, name(k)),
						` ${dayDate(k.date)}${expected}: apply by 9pm ${dayDate(at)} (${when(n)}).`,
					),
		);
	}
	if (items.length === 0) return null;
	return h(
		"div",
		{ class: "callout key-dates-reminder", role: "note" },
		h("strong", {}, "Coming up"),
		h("ul", {}, items),
		more ? h("a", { href: more, class: "more" }, "All key dates →") : null,
	);
}

export function keyDatesCard(cal: KeyCalendar): HTMLElement {
	const rows = cal.dates.map((k) => {
		const n = daysFrom(cal.today, k.date);
		return h(
			"tr",
			{ class: k.confirmed ? "" : "expected" },
			h(
				"td",
				{ class: "kd-date" },
				dayDate(k.date),
				h("div", { class: "kd-when muted small" }, when(n)),
			),
			h(
				"td",
				{ class: "kd-event" },
				h("span", {
					class: `swatch bg-${KIND_OF[k.kind]}`,
					"aria-hidden": "true",
				}),
				k.title,
				k.issue_code
					? h("span", { class: "code muted" }, ` ${k.issue_code}`)
					: null,
				k.issue_date && k.kind !== "ssb_open"
					? h(
							"div",
							{ class: "muted small" },
							`Issued ${fmt.date(k.issue_date)}`,
						)
					: null,
			),
			h(
				"td",
				{ class: k.apply_by ? "kd-apply" : "kd-apply none" },
				// Shown only in the stacked layout on narrow screens, where there's no column header.
				h("span", { class: "kd-label" }, "Apply by 9pm "),
				k.apply_by ? dayDate(k.apply_by) : "—",
			),
			h(
				"td",
				{ class: "kd-status" },
				k.confirmed ? "Announced" : h("span", { class: "muted" }, "Expected"),
			),
		);
	});
	return h(
		"section",
		{ class: "card" },
		h(
			"h2",
			{ class: "with-info" },
			"Next 60 days",
			infoTip(
				"About these dates",
				notes([
					[
						"Announced",
						"From MAS, which publishes each auction about a week ahead.",
					],
					[
						"Expected",
						"Follows MAS's usual schedule, and can move around public holidays.",
					],
					[
						"Auctions",
						"Banks take cash applications until 9pm the day before. CPF and SRS applications close earlier.",
					],
					["SSBs", "Applications close at 9pm on the closing day."],
				]),
			),
		),
		rows.length === 0
			? h("p", { class: "muted" }, "Nothing in the next 60 days.")
			: h(
					"table",
					{ class: "data key-dates" },
					h(
						"thead",
						{},
						h(
							"tr",
							{},
							h("th", {}, "Date"),
							h("th", {}, "Event"),
							h("th", {}, "Apply by 9pm"),
							h("th", {}, "Status"),
						),
					),
					h("tbody", {}, rows),
				),
	);
}
