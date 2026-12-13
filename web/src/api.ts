// What the views ask for. There's no server: the maths is the Rust core compiled to WebAssembly
// (crates/wasm), the holdings stay in this browser's localStorage, and MAS's data is the
// data/mas.json the scheduled build fetches.

import type {
	Cashflow,
	Holding,
	HoldingInput,
	HoldingView,
	KeyCalendar,
	MasLookup,
	NpvReport,
	SsbCompareRow,
	SsbPortfolioCurve,
	SsbProjection,
	Summary,
} from "./types";
import init, * as core from "./wasm/sgbonds.js";

export class ApiError extends Error {}

const KEY = "sg-bonds:holdings";

/** Today in Singapore, as YYYY-MM-DD. */
export function todaySg(): string {
	return new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Singapore" });
}

function loadHoldings(): string {
	try {
		return localStorage.getItem(KEY) ?? "[]";
	} catch {
		return "[]";
	}
}

function saveHoldings(holdings: unknown) {
	try {
		localStorage.setItem(KEY, JSON.stringify(holdings));
	} catch {
		throw new ApiError(
			"Couldn't save: this browser isn't letting the page store data (private mode?)",
		);
	}
}

/** When the MAS data was fetched, once it has loaded. */
export let masFetchedAt: string | null = null;

const ready: Promise<void> = (async () => {
	const [, mas] = await Promise.all([
		init({ module_or_path: "sgbonds_bg.wasm" }),
		fetch("data/mas.json").then((r) => {
			if (!r.ok) throw new ApiError(`Couldn't load the MAS data (${r.status})`);
			return r.text();
		}),
	]);
	core.load_mas(mas);
	masFetchedAt =
		(JSON.parse(mas) as { fetched_at?: string }).fetched_at ?? null;
})();

/** Run a core function once it's loaded, as JSON in and out, its errors as ApiError. */
async function call<T>(f: () => string): Promise<T> {
	await ready;
	try {
		return JSON.parse(f()) as T;
	} catch (e) {
		throw new ApiError((e as Error).message ?? String(e));
	}
}

/** The same, for a change to the holdings: save the new list, return the changed holding. */
async function change(f: (holdings: string) => string): Promise<HoldingView> {
	const r = await call<{ holdings: Holding[]; view: HoldingView }>(() =>
		f(loadHoldings()),
	);
	saveHoldings(r.holdings);
	return r.view;
}

export const api = {
	holdings: () =>
		call<HoldingView[]>(() => core.list(loadHoldings(), todaySg())),
	create: (h: HoldingInput) =>
		change((all) =>
			core.create(all, JSON.stringify(h), crypto.randomUUID(), todaySg()),
		),
	update: (id: string, h: HoldingInput) =>
		change((all) => core.replace(all, id, JSON.stringify(h), todaySg())),
	remove: async (id: string) => {
		saveHoldings(await call<Holding[]>(() => core.remove(loadHoldings(), id)));
	},
	/** Redeem an SSB at par, or sell a T-bill / SGS bond at `price` per $100 face. */
	redeem: (id: string, date: string, amount: number, price?: number) =>
		change((all) =>
			core.add_redemption(
				all,
				id,
				JSON.stringify({ date, amount, price: price ?? null }),
				crypto.randomUUID(),
				todaySg(),
			),
		),
	undoRedemption: (id: string, rid: string) =>
		change((all) => core.remove_redemption(all, id, rid, todaySg())),
	summary: (months = 24) =>
		call<Summary>(() => core.summary(loadHoldings(), todaySg(), months)),
	cashflows: (from?: string, to?: string) =>
		call<Cashflow[]>(() =>
			core.cashflows(loadHoldings(), from || todaySg(), to ?? ""),
		),
	ssbProjection: () => call<SsbProjection>(() => core.ssb_projection()),
	masLookup: (code: string) => call<MasLookup>(() => core.mas_lookup(code)),
	ssbCompare: () =>
		call<SsbCompareRow[]>(() => core.ssb_compare(loadHoldings(), todaySg())),
	npv: () => call<NpvReport>(() => core.npv(loadHoldings(), todaySg())),
	ssbPortfolioCurve: () =>
		call<SsbPortfolioCurve>(() => core.ssb_portfolio_curve(loadHoldings())),
	calendar: (days = 60) =>
		call<KeyCalendar>(() => core.calendar(todaySg(), days)),
	export: () => call<Holding[]>(() => loadHoldings()),
	import: async (holdings: Holding[]) => {
		const ok = await call<Holding[]>(() =>
			core.import_holdings(JSON.stringify(holdings)),
		);
		saveHoldings(ok);
		return { imported: ok.length };
	},
	calcTbill: (yield_pct: number, days: number, face: number) =>
		call<{ price: number; cost: number; interest: number }>(() =>
			core.calc_tbill(yield_pct, days, face),
		),
	calcSgs: (p: {
		coupon_rate: number;
		maturity: string;
		settle?: string;
		clean_price?: number;
		yield_pct?: number;
	}) =>
		call<{
			clean_price: number;
			accrued: number;
			dirty_price: number;
			yield_pct: number;
			next_coupon: string;
			remaining_coupons: number;
		}>(() =>
			core.calc_sgs(
				p.coupon_rate,
				p.maturity,
				p.settle || todaySg(),
				p.clean_price ?? Number.NaN,
				p.yield_pct ?? Number.NaN,
			),
		),
	calcSsb: (rates: number[]) =>
		call<{ average_returns: number[]; interest_per_1000: number[] }>(() =>
			core.calc_ssb(new Float64Array(rates)),
		),
};
