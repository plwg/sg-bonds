import { api } from "../api";
import {
	addMonthsIso,
	download,
	fmt,
	h,
	modal,
	onAsync,
	toast,
	todayIso,
} from "../dom";
import { sampleButton } from "../sample";
import { makeSortable } from "../sortable";
import {
	FUNDING_LABEL,
	type Funding,
	type Holding,
	type HoldingInput,
	type HoldingView,
	KIND_LABEL,
	KINDS,
	type Kind,
	type MasTranche,
	STATUS_LABEL,
} from "../types";

type Filter = { kind: Kind | "all"; showClosed: boolean };
const filter: Filter = { kind: "all", showClosed: false };

export async function holdingsView(root: HTMLElement): Promise<void> {
	const holdings = await api.holdings();
	const rerender = onAsync(() => holdingsView(root));

	const visible = holdings.filter(
		(v) =>
			(filter.kind === "all" || v.kind === filter.kind) &&
			(filter.showClosed || v.status === "active" || v.status === "pending"),
	);

	const kindSelect = h(
		"select",
		{
			"aria-label": "Instrument type",
			onchange: (e: Event) => {
				filter.kind = (e.target as HTMLSelectElement).value as Filter["kind"];
				rerender();
			},
		},
		h("option", { value: "all" }, "All instruments"),
		KINDS.map((k) =>
			h("option", { value: k, selected: filter.kind === k }, KIND_LABEL[k]),
		),
	);

	const closedToggle = h(
		"label",
		{ class: "check" },
		h("input", {
			type: "checkbox",
			checked: filter.showClosed,
			onchange: (e: Event) => {
				filter.showClosed = (e.target as HTMLInputElement).checked;
				rerender();
			},
		}),
		"Show matured & redeemed",
	);

	root.replaceChildren(
		h(
			"div",
			{ class: "page-head" },
			h("h1", {}, "Holdings"),
			h(
				"div",
				{ class: "inline" },
				...backupButtons(rerender),
				h(
					"button",
					{
						class: "btn primary",
						onclick: () => openHoldingForm(null, rerender),
					},
					"+ Add holding",
				),
			),
		),
		h("div", { class: "toolbar" }, kindSelect, closedToggle),
		visible.length === 0
			? h(
					"div",
					{ class: "empty-state" },
					h(
						"p",
						{},
						holdings.length === 0
							? "No holdings yet. Add your first T-bill, Savings Bond or SGS bond."
							: "No holdings match this filter.",
					),
					holdings.length === 0 ? sampleButton() : null,
				)
			: h(
					"div",
					{ class: "card table-scroll" },
					makeSortable(
						h(
							"table",
							{ class: "data holdings" },
							h(
								"thead",
								{},
								h(
									"tr",
									{},
									h("th", {}, "Issue"),
									h("th", {}, "Type"),
									h("th", {}, "Funding"),
									h("th", { class: "num" }, "Face"),
									h("th", { class: "num" }, "Cost"),
									h("th", { class: "num" }, "Value"),
									h(
										"th",
										{ class: "num", title: "Yield locked in when you bought" },
										"Yield at buy",
									),
									h(
										"th",
										{
											class: "num",
											title:
												"Yield to maturity from today's value, counting only the payments still to come",
										},
										"YTM now",
									),
									h(
										"th",
										{
											class: "num",
											title:
												"Macaulay duration: the average time to the payments still to come, weighted by their value today. SSBs can be redeemed at par in any month, so their price barely moves with rates",
										},
										"Duration",
									),
									h("th", {}, "Maturity"),
									h("th", {}, "Next payment"),
									h("th", {}, ""),
								),
							),
							h(
								"tbody",
								{},
								visible.map((v) => row(v, rerender)),
							),
						),
						"holdings",
					),
				),
	);
}

function row(v: HoldingView, rerender: () => void) {
	const closed = v.status === "matured" || v.status === "redeemed";
	return h(
		"tr",
		{ class: closed ? "closed" : "" },
		h(
			"td",
			{},
			h(
				"button",
				{
					class: "link code",
					onclick: onAsync(() => openSchedule(v)),
					title: "View cashflow schedule",
				},
				v.issue_code,
			),
			v.note ? h("div", { class: "muted small" }, v.note) : null,
		),
		h(
			"td",
			{},
			h("span", { class: `tag tag-${v.kind}` }, KIND_LABEL[v.kind]),
			v.status !== "active"
				? h("span", { class: "status" }, statusLabel(v))
				: null,
		),
		h("td", {}, FUNDING_LABEL[v.funding]),
		h(
			"td",
			{ class: "num", "data-sort": v.outstanding || v.face_value },
			fmt.money0(v.outstanding || v.face_value),
			v.redemptions.length > 0 && v.outstanding !== v.face_value
				? h("div", { class: "muted small" }, `of ${fmt.money0(v.face_value)}`)
				: null,
		),
		h("td", { class: "num" }, fmt.money(v.cost)),
		h("td", { class: "num" }, closed ? "—" : fmt.money(v.current_value)),
		h("td", { class: "num" }, fmt.pct(v.yield_pct)),
		h(
			"td",
			{ class: "num" },
			v.yield_to_maturity === null ? "—" : fmt.pct(v.yield_to_maturity),
		),
		h("td", { class: "num" }, fmt.years(v.duration)),
		h(
			"td",
			{ "data-sort": v.maturity_date },
			fmt.date(v.maturity_date),
			!closed
				? h("div", { class: "muted small" }, `${v.days_to_maturity} days`)
				: null,
		),
		h(
			"td",
			{ "data-sort": v.next_payment?.date },
			v.next_payment
				? [
						fmt.date(v.next_payment.date),
						h(
							"div",
							{ class: "muted small" },
							fmt.money(v.next_payment.amount),
						),
					]
				: "—",
		),
		h(
			"td",
			{ class: "actions" },
			v.kind === "ssb" && !closed
				? h(
						"button",
						{ class: "btn small", onclick: () => openRedeem(v, rerender) },
						"Redeem",
					)
				: null,
			v.kind !== "ssb" &&
				(v.status === "active" ||
					(v.status === "redeemed" && v.redemptions.length > 0))
				? h(
						"button",
						{ class: "btn small", onclick: () => openSell(v, rerender) },
						v.status === "active" ? "Sell" : "Sales",
					)
				: null,
			v.kind !== "ssb" && v.status !== "matured" && v.days_to_maturity > 0
				? h(
						"button",
						{
							class: "btn small",
							onclick: () => openHoldingForm(null, rerender, v),
						},
						"Buy more",
					)
				: null,
			h(
				"button",
				{ class: "btn small", onclick: () => openHoldingForm(v, rerender) },
				"Edit",
			),
			h(
				"button",
				{
					class: "btn small danger",
					onclick: onAsync(async () => {
						if (!confirm(`Delete ${v.issue_code}? This cannot be undone.`))
							return;
						try {
							await api.remove(v.id);
							toast(`Deleted ${v.issue_code}`);
							rerender();
						} catch (e) {
							toast((e as Error).message, "error");
						}
					}),
				},
				"Delete",
			),
		),
	);
}

function field(label: string, input: HTMLElement, hint?: string) {
	return h(
		"label",
		{ class: "field" },
		h("span", { class: "field-label" }, label),
		input,
		hint ? h("span", { class: "hint" }, hint) : null,
	);
}

const num = (el: HTMLInputElement) => Number.parseFloat(el.value);

export function openHoldingForm(
	existing: HoldingView | null,
	onSaved: () => void,
	copyOf: HoldingView | null = null,
): void {
	// Values to start from: the holding being edited, or the one being bought more of.
	const src = existing ?? copyOf;
	let kind: Kind = src?.kind ?? "tbill";
	const today = todayIso();

	const inp = (attrs: Record<string, string | number | boolean>) =>
		h("input", { required: true, ...attrs });

	const code = inp({
		value: src?.issue_code ?? "",
		placeholder: "e.g. BS26123Z",
		autocomplete: "off",
	});
	const funding = h(
		"select",
		{},
		(Object.keys(FUNDING_LABEL) as Funding[]).map((f) =>
			h("option", { value: f, selected: src?.funding === f }, FUNDING_LABEL[f]),
		),
	);
	const face = inp({
		type: "number",
		min: 500,
		step: 500,
		value: existing?.face_value ?? 1000,
	});
	const issue = inp({ type: "date", value: src?.issue_date ?? today });
	const maturity = inp({
		type: "date",
		value: src?.maturity_date ?? addMonthsIso(today, 6),
	});
	const purchase = h("input", {
		type: "date",
		value: existing?.purchase_date ?? "",
	});
	const note = h("input", {
		value: existing?.note ?? "",
		placeholder: "Optional",
	});

	// T-bill
	const cutoff = inp({
		type: "number",
		step: "0.01",
		min: 0,
		value: src?.kind === "tbill" ? src.cutoff_yield : "",
		placeholder: "e.g. 1.62",
	});
	// SSB
	const rates = Array.from({ length: 10 }, (_, i) =>
		inp({
			type: "number",
			step: "0.01",
			min: 0,
			"aria-label": `Year ${i + 1} rate`,
			value: src?.kind === "ssb" ? (src.rates[i] ?? "") : "",
		}),
	);
	const ratesPaste = h("input", {
		placeholder: "Paste 10 rates, e.g. 1.43, 1.60, 1.75 …",
		oninput: (e: Event) => {
			const vals = (e.target as HTMLInputElement).value
				.split(/[\s,;]+/)
				.map(Number.parseFloat)
				.filter(Number.isFinite);
			vals.slice(0, 10).forEach((v, i) => {
				const r = rates[i];
				if (r) r.value = String(v);
			});
		},
	});
	// SGS
	const coupon = inp({
		type: "number",
		step: "0.001",
		min: 0,
		value: src?.kind === "sgs" ? src.coupon_rate : "",
	});
	const price = inp({
		type: "number",
		step: "0.001",
		min: 0,
		value: src?.kind === "sgs" ? src.price : 100,
	});
	const market = h("input", {
		type: "number",
		step: "0.001",
		min: 0,
		value: src?.kind === "sgs" ? (src.market_price ?? "") : "",
		placeholder: "Optional",
	});

	// A T-bill bought on the secondary market is often quoted by price.
	const tbillPrice = h("input", {
		type: "number",
		step: "0.0001",
		min: 0,
		placeholder: "e.g. 99.12",
		oninput: () => {
			const p = num(tbillPrice);
			const days = daysBetween(
				purchase.value || issue.value || today,
				maturity.value,
			);
			if (Number.isFinite(p) && p > 0 && days > 0) {
				cutoff.value = ((((100 / p - 1) * 365) / days) * 100).toFixed(3);
			}
		},
	});
	if (copyOf) {
		// A new purchase of the same bond: today, on the secondary market.
		purchase.value = today;
		face.value = "1000";
		note.value = "";
		if (copyOf.kind === "tbill") cutoff.value = "";
		if (copyOf.kind === "sgs") {
			price.value =
				copyOf.market_price != null ? String(copyOf.market_price) : "";
			market.value =
				copyOf.market_price != null ? String(copyOf.market_price) : "";
		}
	}

	const tenorBtn = (label: string, months: number) =>
		h(
			"button",
			{
				type: "button",
				class: "btn small",
				onclick: () => {
					maturity.value = addMonthsIso(issue.value || today, months);
				},
			},
			label,
		);

	const sections: Record<Kind, HTMLElement> = {
		tbill: h(
			"fieldset",
			{},
			h("legend", {}, "T-bill terms"),
			field(
				"Yield you bought at (% p.a.)",
				cutoff,
				"The cut-off yield if bought at auction",
			),
			field("…or price per $100", tbillPrice, "Fills in the yield"),
			h(
				"div",
				{ class: "inline" },
				h("span", { class: "hint" }, "Set tenor:"),
				tenorBtn("6-month", 6),
				tenorBtn("1-year", 12),
			),
		),
		ssb: h(
			"fieldset",
			{},
			h("legend", {}, "Step-up interest rates (% p.a.)"),
			field("Quick fill", ratesPaste),
			h(
				"div",
				{ class: "rates-grid" },
				rates.map((r, i) =>
					h("label", {}, h("span", { class: "hint" }, `Yr ${i + 1}`), r),
				),
			),
		),
		sgs: h(
			"fieldset",
			{},
			h("legend", {}, "Bond terms"),
			h(
				"div",
				{ class: "grid3" },
				field("Coupon (% p.a.)", coupon),
				field("Purchase price", price, "Clean, per $100"),
				field("Market price", market, "For valuation"),
			),
		),
	};

	const kindSelect = h(
		"select",
		{
			disabled: src !== null,
			onchange: (e: Event) => {
				kind = (e.target as HTMLSelectElement).value as Kind;
				syncKind();
			},
		},
		KINDS.map((k) =>
			h("option", { value: k, selected: k === kind }, KIND_LABEL[k]),
		),
	);
	const sectionHost = h("div");
	const purchaseField = field(
		"Purchase / settlement date",
		purchase,
		"Leave blank if bought at the original auction",
	);
	const error = h("p", { class: "form-error", role: "alert" });

	// Prefill from MAS by issue code.
	const lookupStatus = h("p", { class: "muted small", "aria-live": "polite" });
	const tranche = h("select", {});
	const trancheField = field(
		"Bought at auction",
		tranche,
		"Sets the purchase date and price",
	);
	trancheField.hidden = true;
	let tranches: MasTranche[] = [];
	const applyTranche = () => {
		const i = Number(tranche.value);
		const t = tranches[i];
		if (!t) return;
		// The first auction is the original issue; reopenings settle later.
		purchase.value = i === 0 ? "" : t.issue_date;
		if (t.cutoff_price !== null) price.value = String(t.cutoff_price);
	};
	tranche.addEventListener("change", applyTranche);

	let lastLooked = "";
	const fetchFromMas = async () => {
		const c = code.value.trim().toUpperCase();
		if (!c || c === lastLooked) return;
		lastLooked = c;
		lookupStatus.textContent = `Looking up ${c} on MAS…`;
		fetchBtn.disabled = true;
		try {
			const m = await api.masLookup(c);
			code.value = m.issue_code;
			if (existing && m.kind !== kind) {
				lookupStatus.textContent = `${c} is a ${KIND_LABEL[m.kind]} on MAS, not a ${KIND_LABEL[kind]}.`;
				return;
			}
			kind = m.kind;
			kindSelect.value = kind;
			syncKind();
			issue.value = m.issue_date;
			maturity.value = m.maturity_date;
			const filled = ["issue and maturity dates"];
			if (m.kind === "tbill") {
				if (m.cutoff_yield !== null) {
					cutoff.value = String(m.cutoff_yield);
					filled.push("cut-off yield");
				} else {
					cutoff.value = "";
					filled.push("no cut-off yield yet (auction not held)");
				}
			} else if (m.kind === "ssb" && m.rates) {
				m.rates.forEach((r, i) => {
					const el = rates[i];
					if (el) el.value = String(r);
				});
				filled.push("step-up rates");
			} else if (m.kind === "sgs") {
				if (m.coupon_rate !== null) {
					coupon.value = String(m.coupon_rate);
					filled.push("coupon");
				}
				tranches = m.tranches;
				tranche.replaceChildren(
					...tranches.map((t, i) =>
						h(
							"option",
							{ value: i },
							`${fmt.date(t.issue_date)}${i === 0 ? " (original issue)" : " (reopening)"}${
								t.cutoff_yield !== null
									? ` · ${fmt.pct(t.cutoff_yield)} · ${t.cutoff_price?.toFixed(3) ?? ""}`
									: " · not auctioned yet"
							}`,
						),
					),
				);
				trancheField.hidden = tranches.length === 0;
				if (tranches.length > 0) {
					tranche.value = String(tranches.length - 1);
					applyTranche();
					filled.push("auction price");
				}
			}
			lookupStatus.textContent = `From MAS: ${filled.join(", ")}.`;
		} catch (err) {
			lookupStatus.textContent = (err as Error).message;
		} finally {
			fetchBtn.disabled = false;
		}
	};
	const fetchBtn = h(
		"button",
		{
			type: "button",
			class: "btn small",
			onclick: () => {
				lastLooked = "";
				void fetchFromMas();
			},
		},
		"Fetch from MAS",
	);
	if (!existing) code.addEventListener("change", () => void fetchFromMas());

	const syncKind = () => {
		sectionHost.replaceChildren(sections[kind]);
		face.step = kind === "ssb" ? "500" : "1000";
		face.min = face.step;
		purchaseField.hidden = kind === "ssb";
		trancheField.hidden = kind !== "sgs" || tranches.length === 0;
		const cpf = funding.querySelector<HTMLOptionElement>(
			'option[value="cpf_oa"]',
		);
		if (cpf) cpf.disabled = kind === "ssb";
		if (kind === "ssb" && funding.value === "cpf_oa") funding.value = "cash";
		if (!existing && kind === "ssb") {
			maturity.value = addMonthsIso(issue.value || today, 120);
		}
	};
	issue.addEventListener("change", () => {
		if (!existing && kind === "ssb") {
			maturity.value = addMonthsIso(issue.value, 120);
		}
	});

	const form = h(
		"form",
		{ class: "form", method: "dialog" },
		h(
			"div",
			{ class: "grid2" },
			field("Instrument", kindSelect),
			field("Issue code", h("div", { class: "inline lookup" }, code, fetchBtn)),
			field("Face value (S$)", face),
			field("Funding", funding),
			field("Issue date", issue),
			field("Maturity date", maturity),
		),
		lookupStatus,
		trancheField,
		purchaseField,
		sectionHost,
		field("Note", note),
		error,
		h(
			"div",
			{ class: "modal-foot" },
			h(
				"button",
				{ type: "button", class: "btn", onclick: () => dlg.close() },
				"Cancel",
			),
			h(
				"button",
				{ type: "submit", class: "btn primary" },
				existing ? "Save" : "Add",
			),
		),
	);
	syncKind();

	form.addEventListener(
		"submit",
		onAsync(async (e) => {
			e.preventDefault();
			error.textContent = "";
			const base = {
				issue_code: code.value,
				note: note.value,
				face_value: num(face),
				issue_date: issue.value,
				maturity_date: maturity.value,
				purchase_date: kind === "ssb" ? null : purchase.value || null,
				funding: funding.value as Funding,
			};
			let body: HoldingInput;
			if (kind === "tbill") {
				body = { ...base, kind, cutoff_yield: num(cutoff) };
			} else if (kind === "ssb") {
				body = { ...base, kind, rates: rates.map(num) };
			} else {
				const mp = num(market);
				body = {
					...base,
					kind,
					coupon_rate: num(coupon),
					price: num(price),
					market_price: Number.isFinite(mp) ? mp : null,
				};
			}
			try {
				if (existing) await api.update(existing.id, body);
				else await api.create(body);
				toast(
					`${existing ? "Updated" : "Added"} ${body.issue_code.toUpperCase()}`,
				);
				dlg.close();
				onSaved();
			} catch (err) {
				error.textContent = (err as Error).message;
			}
		}),
	);

	const dlg = modal(
		existing
			? `Edit ${existing.issue_code}`
			: copyOf
				? `Buy more ${copyOf.issue_code}`
				: "Add holding",
		form,
	);
}

// ---- SSB redemption dates (weekends only; fixed holidays are rare on these days)

const iso = (d: Date) =>
	`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const isBiz = (d: Date) => d.getDay() !== 0 && d.getDay() !== 6;

/** n-th business day (1-based) of the month. */
function nthBizDay(year: number, month: number, n: number): Date {
	const d = new Date(year, month, 1);
	let seen = isBiz(d) ? 1 : 0;
	while (seen < n) {
		d.setDate(d.getDate() + 1);
		if (isBiz(d)) seen++;
	}
	return d;
}

/** n-th last business day (1-based) of the month. */
function nthLastBizDay(year: number, month: number, n: number): Date {
	const d = new Date(year, month + 1, 0);
	let seen = isBiz(d) ? 1 : 0;
	while (seen < n) {
		d.setDate(d.getDate() - 1);
		if (isBiz(d)) seen++;
	}
	return d;
}

/**
 * Requests close on the 4th last business day of the month; principal and accrued
 * interest are paid on the 2nd business day of the next month.
 */
function redemptionWindow(today: Date) {
	let y = today.getFullYear();
	let m = today.getMonth();
	if (iso(today) > iso(nthLastBizDay(y, m, 4))) {
		m += 1;
		if (m > 11) {
			m = 0;
			y += 1;
		}
	}
	return {
		deadline: iso(nthLastBizDay(y, m, 4)),
		payout: iso(nthBizDay(y, m + 1, 2)),
	};
}

/** Accrued interest on `amount` up to `date`, matching how the server counts it. */
function ssbAccrued(v: HoldingView, amount: number, date: string): number {
	if (v.kind !== "ssb") return 0;
	const issue = new Date(`${v.issue_date}T00:00:00`);
	const pay = (k: number) =>
		iso(nthBizDay(issue.getFullYear(), issue.getMonth() + 6 * k, 1));
	let k = 0;
	while (pay(k + 1) <= date) k++;
	const start = pay(k);
	const end = [pay(k + 1), v.maturity_date].sort()[0] ?? v.maturity_date;
	const days = (a: string, b: string) =>
		Math.round(
			(new Date(`${b}T00:00:00`).getTime() -
				new Date(`${a}T00:00:00`).getTime()) /
				86_400_000,
		);
	const rate = v.rates[Math.floor(k / 2)] ?? 0;
	return ((amount * rate) / 200) * (days(start, date) / days(start, end));
}

/** "Redeemed" for an SSB; a T-bill or SGS bond that's been fully sold is "Sold". */
const statusLabel = (v: HoldingView) =>
	v.status === "redeemed" && v.kind !== "ssb" ? "Sold" : STATUS_LABEL[v.status];

const daysBetween = (a: string, b: string) =>
	Math.round(
		(new Date(`${b}T00:00:00`).getTime() -
			new Date(`${a}T00:00:00`).getTime()) /
			86_400_000,
	);

function openSell(v: HoldingView, onSaved: () => void): void {
	if (v.kind === "ssb") return;
	const today = todayIso();
	const amount = h("input", {
		type: "number",
		min: 1000,
		step: 1000,
		max: v.outstanding,
		value: v.outstanding,
		required: true,
	});
	const date = h("input", {
		type: "date",
		required: true,
		value: today,
		min: v.purchase_date ?? v.issue_date,
		max: v.maturity_date,
	});
	const price = h("input", {
		type: "number",
		step: "0.001",
		min: 0,
		required: true,
		placeholder: "per $100 face",
	});
	const yieldIn = h("input", {
		type: "number",
		step: "0.001",
		placeholder: "% p.a.",
	});
	const error = h("p", { class: "form-error", role: "alert" });
	const preview = h("dl", { class: "payout" });
	let accrued100 = 0;

	// Price ↔ yield for a T-bill: price = 100 / (1 + y × days/365).
	const tbillDays = () => Math.max(daysBetween(date.value, v.maturity_date), 1);
	const priceFromYield = async () => {
		const y = num(yieldIn);
		if (!Number.isFinite(y)) return;
		if (v.kind === "tbill") {
			price.value = (100 / (1 + (y / 100) * (tbillDays() / 365))).toFixed(4);
		} else {
			const r = await api.calcSgs({
				coupon_rate: v.coupon_rate,
				maturity: v.maturity_date,
				settle: date.value,
				yield_pct: y,
			});
			price.value = r.clean_price.toFixed(3);
		}
	};
	const yieldFromPrice = async () => {
		const p = num(price);
		if (!Number.isFinite(p) || p <= 0) return;
		if (v.kind === "tbill") {
			yieldIn.value = ((((100 / p - 1) * 365) / tbillDays()) * 100).toFixed(3);
			accrued100 = 0;
		} else {
			const r = await api.calcSgs({
				coupon_rate: v.coupon_rate,
				maturity: v.maturity_date,
				settle: date.value,
				clean_price: p,
			});
			yieldIn.value = r.yield_pct.toFixed(3);
			accrued100 = r.accrued;
		}
	};

	const basis100 = v.kind === "sgs" ? v.price : (v.cost / v.outstanding) * 100;
	const update = () => {
		const a = num(amount);
		const p = num(price);
		const ok = Number.isFinite(a) && a > 0 && Number.isFinite(p) && p > 0;
		const clean = ok ? (a * p) / 100 : 0;
		const ai = ok ? (a * accrued100) / 100 : 0;
		const gain = ok ? (a * (p - basis100)) / 100 : 0;
		preview.replaceChildren(
			h("dt", {}, "Sale price"),
			h("dd", {}, ok ? fmt.money(clean) : "—"),
			...(v.kind === "sgs"
				? [
						h("dt", {}, "Accrued interest from buyer"),
						h("dd", {}, ok ? fmt.money(ai) : "—"),
					]
				: []),
			h("dt", { class: "total" }, "You receive"),
			h("dd", { class: "total" }, ok ? fmt.money(clean + ai) : "—"),
			h(
				"dt",
				{},
				v.kind === "sgs"
					? `Gain vs ${v.price.toFixed(3)} you paid`
					: "Gain vs what it cost",
			),
			h(
				"dd",
				{},
				ok ? `${gain >= 0 ? "+" : "−"}${fmt.money(Math.abs(gain))}` : "—",
			),
			h("dt", {}, "Left in this holding"),
			h("dd", {}, ok ? fmt.money0(Math.max(v.outstanding - a, 0)) : "—"),
		);
		error.textContent =
			ok && a % 1000 !== 0
				? "Sales are in multiples of $1,000."
				: ok && a > v.outstanding
					? `You only hold ${fmt.money0(v.outstanding)}.`
					: "";
	};
	const refresh = async () => {
		try {
			await yieldFromPrice();
		} catch {
			// Leave the yield blank if the calculator can't price it.
		}
		update();
	};
	price.addEventListener("input", () => void refresh());
	amount.addEventListener("input", update);
	date.addEventListener("change", () => void refresh());
	yieldIn.addEventListener(
		"input",
		onAsync(async () => {
			try {
				await priceFromYield();
				await yieldFromPrice();
			} catch {
				// ignore until the yield is complete
			}
			update();
		}),
	);

	// Start from the market price you entered, or the value the app carries it at.
	const start =
		v.kind === "sgs" && v.market_price != null
			? v.market_price
			: ((v.current_value - v.accrued_interest) / v.outstanding) * 100;
	price.value = v.kind === "sgs" ? start.toFixed(3) : start.toFixed(4);

	const form = h(
		"form",
		{ class: "form" },
		h(
			"p",
			{ class: "muted" },
			`Outstanding: ${fmt.money0(v.outstanding)}. Enter the price your bank or broker quotes, or the yield, and the settlement date. ${
				v.kind === "sgs"
					? "SGS bonds trade at a clean price; the buyer also pays you the interest accrued since the last coupon."
					: "T-bills are quoted by yield; the price is 100 / (1 + yield × days left / 365)."
			}`,
		),
		h(
			"div",
			{ class: "grid2" },
			field("Face value to sell (S$)", amount, "Multiples of $1,000"),
			field("Settlement date", date),
			field(v.kind === "sgs" ? "Clean price" : "Price", price, "Per $100 face"),
			field("Yield to the buyer (% p.a.)", yieldIn),
		),
		h(
			"div",
			{ class: "inline" },
			h("span", { class: "hint" }, "Amount:"),
			h(
				"button",
				{
					type: "button",
					class: "btn small",
					onclick: () => {
						amount.value = String(v.outstanding);
						update();
					},
				},
				"All",
			),
		),
		preview,
		error,
		v.redemptions.length === 0
			? null
			: h(
					"div",
					{},
					h("h3", {}, "Recorded sales"),
					h(
						"ul",
						{ class: "plain-list" },
						v.redemptions.map((r) =>
							h(
								"li",
								{},
								`${fmt.date(r.date)} — ${fmt.money0(r.amount)} at ${r.price?.toFixed(3) ?? "par"}`,
								h(
									"button",
									{
										type: "button",
										class: "btn small",
										onclick: onAsync(async () => {
											await api.undoRedemption(v.id, r.id);
											toast("Sale removed");
											dlg.close();
											onSaved();
										}),
									},
									"Undo",
								),
							),
						),
					),
				),
		h(
			"div",
			{ class: "modal-foot" },
			h(
				"button",
				{ type: "button", class: "btn", onclick: () => dlg.close() },
				"Cancel",
			),
			h("button", { type: "submit", class: "btn primary" }, "Record sale"),
		),
	);
	form.addEventListener(
		"submit",
		onAsync(async (e) => {
			e.preventDefault();
			try {
				await api.redeem(v.id, date.value, num(amount), num(price));
				toast(`Recorded sale of ${fmt.money0(num(amount))} ${v.issue_code}`);
				dlg.close();
				onSaved();
			} catch (err) {
				error.textContent = (err as Error).message;
			}
		}),
	);
	const dlg = modal(`Sell ${v.issue_code}`, form);
	void refresh();
}

function openRedeem(v: HoldingView, onSaved: () => void): void {
	const win = redemptionWindow(new Date());
	const amount = h("input", {
		type: "number",
		min: 500,
		step: 500,
		max: v.outstanding,
		value: v.outstanding,
		required: true,
	});
	const date = h("input", { type: "date", required: true, value: win.payout });
	const error = h("p", { class: "form-error", role: "alert" });
	const preview = h("dl", { class: "payout" });
	const quick = (label: string, value: number) =>
		h(
			"button",
			{
				type: "button",
				class: "btn small",
				onclick: () => {
					amount.value = String(value);
					update();
				},
			},
			label,
		);
	const half = Math.floor(v.outstanding / 1000) * 500;

	const update = () => {
		const a = num(amount);
		const ok = Number.isFinite(a) && a > 0 && date.value;
		const ai = ok ? ssbAccrued(v, a, date.value) : 0;
		preview.replaceChildren(
			h("dt", {}, "Principal"),
			h("dd", {}, ok ? fmt.money(a) : "—"),
			h("dt", {}, "Accrued interest (approx.)"),
			h("dd", {}, ok ? fmt.money(ai) : "—"),
			h("dt", { class: "total" }, "You receive"),
			h("dd", { class: "total" }, ok ? fmt.money(a + ai) : "—"),
			h("dt", {}, "Left in this bond"),
			h("dd", {}, ok ? fmt.money0(Math.max(v.outstanding - a, 0)) : "—"),
		);
		error.textContent =
			ok && a % 500 !== 0
				? "Redemptions are in multiples of $500."
				: ok && a > v.outstanding
					? `You only hold ${fmt.money0(v.outstanding)}.`
					: "";
	};
	amount.addEventListener("input", update);
	date.addEventListener("input", update);

	const list =
		v.redemptions.length === 0
			? null
			: h(
					"div",
					{},
					h("h3", {}, "Recorded redemptions"),
					h(
						"ul",
						{ class: "plain-list" },
						v.redemptions.map((r) =>
							h(
								"li",
								{},
								`${fmt.date(r.date)} — ${fmt.money0(r.amount)}`,
								h(
									"button",
									{
										type: "button",
										class: "btn small",
										onclick: onAsync(async () => {
											await api.undoRedemption(v.id, r.id);
											toast("Redemption removed");
											dlg.close();
											onSaved();
										}),
									},
									"Undo",
								),
							),
						),
					),
				);

	const form = h(
		"form",
		{ class: "form" },
		h(
			"p",
			{ class: "muted" },
			`Outstanding: ${fmt.money0(v.outstanding)}. Request through your bank's app or ATM by 9pm on ${fmt.date(win.deadline)} (the 4th last business day of the month). Principal and accrued interest are paid on ${fmt.date(win.payout)}. There is a $2 fee per redemption.`,
		),
		h(
			"div",
			{ class: "grid2" },
			field("Amount (S$)", amount, "Multiples of $500"),
			field("Payout date", date),
		),
		h(
			"div",
			{ class: "inline" },
			h("span", { class: "hint" }, "Amount:"),
			quick("All", v.outstanding),
			half >= 500 && half < v.outstanding ? quick("Half", half) : null,
			v.outstanding > 500 ? quick("$500", 500) : null,
		),
		preview,
		error,
		list,
		h(
			"div",
			{ class: "modal-foot" },
			h(
				"button",
				{ type: "button", class: "btn", onclick: () => dlg.close() },
				"Cancel",
			),
			h(
				"button",
				{ type: "submit", class: "btn primary" },
				"Record redemption",
			),
		),
	);
	update();
	form.addEventListener(
		"submit",
		onAsync(async (e) => {
			e.preventDefault();
			try {
				await api.redeem(v.id, date.value, num(amount));
				toast(`Recorded redemption of ${fmt.money0(num(amount))}`);
				dlg.close();
				onSaved();
			} catch (err) {
				error.textContent = (err as Error).message;
			}
		}),
	);
	const dlg = modal(`Redeem ${v.issue_code}`, form);
}

async function openSchedule(v: HoldingView): Promise<void> {
	const flows = (await api.cashflows(v.issue_date)).filter(
		(f) => f.holding_id === v.id,
	);
	const today = todayIso();
	let total = 0;
	const body = h(
		"div",
		{},
		h(
			"dl",
			{ class: "facts" },
			h("dt", {}, "Type"),
			h("dd", {}, KIND_LABEL[v.kind]),
			h("dt", {}, "Issue → maturity"),
			h("dd", {}, `${fmt.date(v.issue_date)} → ${fmt.date(v.maturity_date)}`),
			h("dt", {}, "Cost"),
			h("dd", {}, fmt.money(v.cost)),
			h("dt", {}, "Yield at purchase"),
			h("dd", {}, fmt.pct(v.yield_pct)),
			h("dt", {}, "Yield to maturity now"),
			h(
				"dd",
				{},
				v.yield_to_maturity === null
					? "—"
					: `${fmt.pct(v.yield_to_maturity)} on remaining payments`,
			),
			h("dt", {}, "Macaulay duration"),
			h("dd", {}, fmt.years(v.duration)),
			h("dt", {}, "Lifetime interest"),
			h("dd", {}, fmt.money(v.total_interest)),
			h("dt", {}, "Received to date"),
			h("dd", {}, fmt.money(v.interest_received)),
			v.redemptions.length > 0
				? [
						h("dt", {}, v.kind === "ssb" ? "Redeemed" : "Sold"),
						h(
							"dd",
							{},
							v.redemptions
								.map(
									(r) =>
										`${fmt.money0(r.amount)} on ${fmt.date(r.date)}${
											r.price != null ? ` at ${r.price.toFixed(3)}` : ""
										}`,
								)
								.join(" · "),
						),
					]
				: null,
			v.kind !== "ssb" && v.redemptions.length > 0
				? [
						h("dt", {}, "Realised gain on sales"),
						h(
							"dd",
							{},
							`${v.realised_gain >= 0 ? "+" : "−"}${fmt.money(Math.abs(v.realised_gain))}`,
						),
					]
				: null,
			v.kind === "ssb"
				? [
						h("dt", {}, "Step-up rates"),
						h("dd", {}, v.rates.map((r) => r.toFixed(2)).join(" · ")),
					]
				: null,
		),
		h(
			"div",
			{ class: "table-scroll schedule" },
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
							h("th", {}, "Type"),
							h("th", { class: "num" }, "Amount"),
							h("th", { class: "num" }, "Cumulative"),
						),
					),
					h(
						"tbody",
						{},
						flows.map((f) => {
							total += f.amount;
							return h(
								"tr",
								{ class: f.date <= today ? "past" : "" },
								h("td", {}, fmt.date(f.date)),
								h(
									"td",
									{},
									f.flow_type === "interest"
										? v.kind === "tbill"
											? "Discount"
											: "Interest"
										: "Principal",
								),
								h("td", { class: "num" }, fmt.money(f.amount)),
								h("td", { class: "num muted" }, fmt.money(total)),
							);
						}),
					),
				),
				"schedule",
			),
		),
	);
	modal(`${v.issue_code} — schedule`, body);
}

/** Export / import the whole portfolio as JSON. Import replaces everything. */
function backupButtons(rerender: () => void): HTMLElement[] {
	const file = h("input", {
		type: "file",
		accept: "application/json",
		hidden: true,
	});
	file.addEventListener(
		"change",
		onAsync(async () => {
			const f = file.files?.[0];
			file.value = "";
			if (!f) return;
			try {
				const data = JSON.parse(await f.text()) as Holding[];
				if (!Array.isArray(data))
					throw new Error("expected a JSON array of holdings");
				if (
					!confirm(
						`Replace your portfolio with ${data.length} holdings from ${f.name}? Current holdings will be removed.`,
					)
				)
					return;
				const r = await api.import(data);
				toast(`Imported ${r.imported} holdings`);
				rerender();
			} catch (e) {
				toast((e as Error).message, "error");
			}
		}),
	);
	return [
		h(
			"button",
			{
				class: "btn",
				title: "Download all holdings as JSON",
				onclick: onAsync(async () => {
					try {
						const data = await api.export();
						download(
							`sgs-portfolio_${todayIso()}.json`,
							JSON.stringify(data, null, 2),
							"application/json",
						);
					} catch (e) {
						toast((e as Error).message, "error");
					}
				}),
			},
			"Export",
		),
		h(
			"button",
			{
				class: "btn",
				title: "Restore from a JSON export (replaces everything)",
				onclick: () => file.click(),
			},
			"Import…",
		),
		file,
	];
}
