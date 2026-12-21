import { h } from "./ui/dom";

export { h };

const SVG_NS = "http://www.w3.org/2000/svg";

export function s<K extends keyof SVGElementTagNameMap>(
	tag: K,
	attrs: Record<string, string | number> = {},
	...children: (SVGElement | string)[]
): SVGElementTagNameMap[K] {
	const el = document.createElementNS(SVG_NS, tag);
	for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
	el.append(...children);
	return el;
}

const sgd = new Intl.NumberFormat("en-SG", {
	style: "currency",
	currency: "SGD",
	minimumFractionDigits: 2,
	maximumFractionDigits: 2,
});
const sgd0 = new Intl.NumberFormat("en-SG", {
	style: "currency",
	currency: "SGD",
	maximumFractionDigits: 0,
});
const compact = new Intl.NumberFormat("en-SG", {
	notation: "compact",
	maximumFractionDigits: 1,
});

export const fmt = {
	money: (n: number) => sgd.format(n),
	money0: (n: number) => sgd0.format(n),
	/** A share as a signed percent: "+6.41%", "−0.25%", "0.00%". */
	signedPct: (share: number, dp = 2) => {
		const p = Number((share * 100).toFixed(dp));
		if (!Number.isFinite(p)) return "—";
		return `${p > 0 ? "+" : p < 0 ? "−" : ""}${Math.abs(p).toFixed(dp)}%`;
	},
	/** Whole dollars with a sign: "+$1,234", "−$56", "$0". */
	signed0: (n: number) => {
		const r = Math.round(n);
		return `${r > 0 ? "+" : r < 0 ? "−" : ""}${sgd0.format(Math.abs(r))}`;
	},
	compact: (n: number) => `$${compact.format(n)}`,
	pct: (n: number, dp = 2) => (Number.isFinite(n) ? `${n.toFixed(dp)}%` : "—"),
	num: (n: number, dp = 4) => n.toFixed(dp),
	years: (n: number | null) =>
		n !== null && Number.isFinite(n) ? `${n.toFixed(2)} yrs` : "—",
	date: (iso: string) =>
		new Date(`${iso}T00:00:00`).toLocaleDateString("en-SG", {
			day: "numeric",
			month: "short",
			year: "numeric",
		}),
	month: (ym: string) =>
		new Date(`${ym}-01T00:00:00`).toLocaleDateString("en-SG", {
			month: "short",
			year: "2-digit",
		}),
};

export function todayIso(): string {
	const d = new Date();
	const off = d.getTimezoneOffset();
	return new Date(d.getTime() - off * 60_000).toISOString().slice(0, 10);
}

export function addMonthsIso(iso: string, months: number): string {
	const [y, m, d] = iso.split("-").map(Number) as [number, number, number];
	const target = new Date(Date.UTC(y, m - 1 + months, 1));
	const last = new Date(
		Date.UTC(target.getUTCFullYear(), target.getUTCMonth() + 1, 0),
	).getUTCDate();
	target.setUTCDate(Math.min(d, last));
	return target.toISOString().slice(0, 10);
}

let toastTimer: ReturnType<typeof setTimeout> | undefined;

export function toast(message: string, kind: "ok" | "error" = "ok"): void {
	let el = document.getElementById("toast");
	if (!el) {
		el = h("div", { id: "toast", role: "status", "aria-live": "polite" });
		document.body.append(el);
	}
	el.textContent = message;
	el.className = `toast show ${kind}`;
	clearTimeout(toastTimer);
	toastTimer = setTimeout(() => el?.classList.remove("show"), 3500);
}

/** An event handler from an async function: errors it throws show as an error toast. */
export function onAsync<A extends unknown[]>(
	fn: (...args: A) => Promise<unknown>,
): (...args: A) => void {
	return (...args) => {
		fn(...args).catch((e: unknown) => toast((e as Error).message, "error"));
	};
}

export function download(filename: string, content: string, type: string) {
	const url = URL.createObjectURL(new Blob([content], { type }));
	const a = h("a", { href: url, download: filename });
	document.body.append(a);
	a.click();
	a.remove();
	URL.revokeObjectURL(url);
}

/** Open a modal dialog; it removes itself when closed. */
export function modal(title: string, body: HTMLElement): HTMLDialogElement {
	const dlg = h(
		"dialog",
		{ class: "modal" },
		h(
			"div",
			{ class: "modal-head" },
			h("h2", {}, title),
			h(
				"button",
				{
					class: "icon-btn",
					"aria-label": "Close",
					onclick: () => dlg.close(),
				},
				"×",
			),
		),
		body,
	);
	dlg.addEventListener("close", () => dlg.remove());
	document.body.append(dlg);
	dlg.showModal();
	return dlg;
}

/** An ⓘ button that shows `content` on hover or focus; a click or tap pins it open, Escape or a
 * click elsewhere closes it. */
export function infoTip(label: string, content: HTMLElement): HTMLElement {
	const panel = h("div", { class: "info-panel", role: "tooltip" }, content);
	panel.id = `info-${Math.random().toString(36).slice(2)}`;
	const btn = h(
		"button",
		{
			type: "button",
			class: "info-btn",
			"aria-label": label,
			"aria-describedby": panel.id,
			"aria-expanded": "false",
		},
		s(
			"svg",
			{ viewBox: "0 0 16 16", "aria-hidden": "true" },
			s("circle", { cx: 8, cy: 8, r: 7.25, class: "info-ring" }),
			s("circle", { cx: 8, cy: 4.75, r: 1.05, class: "info-dot" }),
			s("path", { d: "M8 7.25v4.75", class: "info-stem" }),
		),
	);
	const tip = h("span", { class: "info-tip" }, btn, panel);
	const set = (open: boolean) => {
		tip.classList.toggle("open", open);
		btn.setAttribute("aria-expanded", String(open));
	};
	btn.addEventListener("click", () => set(!tip.classList.contains("open")));
	tip.addEventListener("keydown", (e) => {
		if (e.key === "Escape") {
			set(false);
			btn.blur();
		}
	});
	const outside = (e: MouseEvent) => {
		// The page re-renders often: drop the listener once the tip has gone.
		if (!tip.isConnected) document.removeEventListener("click", outside);
		else if (!tip.contains(e.target as Node)) set(false);
	};
	document.addEventListener("click", outside);
	return tip;
}

/** Short definitions for an info tip: term on the left, meaning beside it. False entries are
 * left out. */
export function notes(
	items: (
		[string, string | Node | (string | Node)[]] | false | null | undefined
	)[],
): HTMLElement {
	return h(
		"dl",
		{ class: "table-notes" },
		items.flatMap((it) => (it ? [h("dt", {}, it[0]), h("dd", {}, it[1])] : [])),
	);
}
