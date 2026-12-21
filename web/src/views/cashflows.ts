import { api } from "../api";
import { addMonthsIso, download, fmt, h, onAsync, todayIso } from "../dom";
import { makeSortable } from "../sortable";
import { FUNDING_LABEL, KIND_LABEL, KINDS, type Kind } from "../types";

const state = {
	from: todayIso(),
	to: addMonthsIso(todayIso(), 12),
	kind: "all" as Kind | "all",
};

export async function cashflowsView(root: HTMLElement): Promise<void> {
	const all = await api.cashflows(state.from, state.to);
	const flows = all.filter(
		(f) => state.kind === "all" || f.kind === state.kind,
	);
	const rerender = onAsync(() => cashflowsView(root));

	const from = h("input", {
		type: "date",
		value: state.from,
		"aria-label": "From",
		onchange: (e: Event) => {
			state.from = (e.target as HTMLInputElement).value;
			rerender();
		},
	});
	const to = h("input", {
		type: "date",
		value: state.to,
		"aria-label": "To",
		onchange: (e: Event) => {
			state.to = (e.target as HTMLInputElement).value;
			rerender();
		},
	});
	const preset = (label: string, months: number) =>
		h(
			"button",
			{
				class: "btn small",
				onclick: () => {
					state.from = todayIso();
					state.to = addMonthsIso(state.from, months);
					rerender();
				},
			},
			label,
		);
	const kind = h(
		"select",
		{
			"aria-label": "Instrument type",
			onchange: (e: Event) => {
				state.kind = (e.target as HTMLSelectElement).value as Kind | "all";
				rerender();
			},
		},
		h("option", { value: "all" }, "All instruments"),
		KINDS.map((k) =>
			h("option", { value: k, selected: state.kind === k }, KIND_LABEL[k]),
		),
	);

	const interest = flows
		.filter((f) => f.flow_type === "interest")
		.reduce((a, f) => a + f.amount, 0);
	const principal = flows
		.filter((f) => f.flow_type === "principal")
		.reduce((a, f) => a + f.amount, 0);

	// Group rows by month.
	const byMonth = new Map<string, typeof flows>();
	for (const f of flows) {
		const m = f.date.slice(0, 7);
		byMonth.set(m, [...(byMonth.get(m) ?? []), f]);
	}

	const exportCsv = () => {
		const lines = [
			"date,issue_code,type,funding,flow,amount",
			...flows.map((f) =>
				[
					f.date,
					f.issue_code,
					f.kind,
					f.funding,
					f.flow_type,
					f.amount.toFixed(2),
				].join(","),
			),
		];
		download(
			`cashflows_${state.from}_${state.to}.csv`,
			`${lines.join("\n")}\n`,
			"text/csv",
		);
	};

	root.replaceChildren(
		h(
			"div",
			{ class: "page-head" },
			h("h1", {}, "Cashflows"),
			h(
				"button",
				{ class: "btn", onclick: exportCsv, disabled: flows.length === 0 },
				"Export CSV",
			),
		),
		h(
			"div",
			{ class: "toolbar" },
			from,
			h("span", { class: "muted" }, "to"),
			to,
			preset("12M", 12),
			preset("24M", 24),
			preset("5Y", 60),
			kind,
		),
		h(
			"div",
			{ class: "tiles compact" },
			h(
				"div",
				{ class: "tile" },
				h("div", { class: "tile-label" }, "Interest"),
				h("div", { class: "tile-value" }, fmt.money(interest)),
			),
			h(
				"div",
				{ class: "tile" },
				h("div", { class: "tile-label" }, "Principal returned"),
				h("div", { class: "tile-value" }, fmt.money(principal)),
			),
			h(
				"div",
				{ class: "tile" },
				h("div", { class: "tile-label" }, "Total"),
				h("div", { class: "tile-value" }, fmt.money(interest + principal)),
			),
		),
		flows.length === 0
			? h(
					"div",
					{ class: "empty-state" },
					h("p", {}, "No cashflows in this period."),
				)
			: h(
					"div",
					{ class: "card table-scroll" },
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
									h("th", {}, "Issue"),
									h("th", {}, "Funding"),
									h("th", {}, "Flow"),
									h("th", { class: "num" }, "Amount"),
								),
							),
							[...byMonth.entries()].map(([m, rows]) =>
								h(
									"tbody",
									{},
									h(
										"tr",
										{ class: "group" },
										h("th", { colspan: 4 }, fmt.month(m)),
										h(
											"th",
											{ class: "num" },
											fmt.money(rows.reduce((a, f) => a + f.amount, 0)),
										),
									),
									rows.map((f) =>
										h(
											"tr",
											{},
											h("td", {}, fmt.date(f.date)),
											h(
												"td",
												{},
												h("span", {
													class: `swatch bg-${f.kind}`,
													"aria-hidden": "true",
												}),
												h("span", { class: "code" }, f.issue_code),
												h(
													"span",
													{ class: "muted small" },
													` ${KIND_LABEL[f.kind]}`,
												),
											),
											h("td", {}, FUNDING_LABEL[f.funding]),
											h(
												"td",
												{},
												f.flow_type === "principal"
													? "Principal"
													: f.kind === "tbill"
														? "Discount"
														: "Interest",
											),
											h("td", { class: "num" }, fmt.money(f.amount)),
										),
									),
								),
							),
						),
						"cashflows",
					),
				),
	);
}
