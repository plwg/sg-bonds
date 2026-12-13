export type Kind = "tbill" | "ssb" | "sgs";
export type Funding = "cash" | "srs" | "cpf_oa";
export type Status = "pending" | "active" | "matured" | "redeemed";
export type FlowType = "interest" | "principal";

export type Terms =
	| { kind: "tbill"; cutoff_yield: number }
	| { kind: "ssb"; rates: number[] }
	| {
			kind: "sgs";
			coupon_rate: number;
			price: number;
			market_price?: number | null;
	  };

export type HoldingInput = {
	issue_code: string;
	note: string;
	face_value: number;
	issue_date: string;
	maturity_date: string;
	purchase_date?: string | null;
	funding: Funding;
} & Terms;

export interface Redemption {
	id: string;
	date: string;
	amount: number;
	/** Sale price per $100 face; absent for SSB redemptions at par. */
	price?: number | null;
}

export type Holding = HoldingInput & {
	id: string;
	redemptions: Redemption[];
};

export type HoldingView = Holding & {
	status: Status;
	outstanding: number;
	cost: number;
	current_value: number;
	accrued_interest: number;
	yield_pct: number;
	yield_to_maturity: number | null;
	/** Macaulay duration, years; null once matured or redeemed. */
	duration: number | null;
	/** Change in value if its yield rose / fell 1 point (SSBs floored at redemption value). */
	rate_up: number;
	rate_down: number;
	total_interest: number;
	interest_received: number;
	realised_gain: number;
	next_payment: { date: string; amount: number } | null;
	days_to_maturity: number;
};

export interface Cashflow {
	date: string;
	holding_id: string;
	issue_code: string;
	kind: Kind;
	funding: Funding;
	flow_type: FlowType;
	amount: number;
}

export interface Bucket {
	key: string;
	count: number;
	face: number;
	cost: number;
	value: number;
	weighted_yield: number;
	weighted_ytm: number;
	/** Value-weighted Macaulay duration, years. */
	duration: number;
	rate_up: number;
	rate_down: number;
}

export interface LadderRung {
	label: string;
	tbill: number;
	ssb: number;
	sgs: number;
}

export interface MonthFlow {
	month: string;
	tbill: number;
	ssb: number;
	sgs: number;
	interest: number;
	principal: number;
	tbill_interest: number;
	ssb_interest: number;
	sgs_interest: number;
}

export interface Summary {
	as_of: string;
	holdings: number;
	active: number;
	total_face: number;
	total_cost: number;
	total_value: number;
	accrued_interest: number;
	weighted_yield: number;
	weighted_ytm: number;
	duration: number;
	rate_up: number;
	rate_down: number;
	income_next_12m: number;
	interest_received: number;
	by_kind: Bucket[];
	by_funding: Bucket[];
	maturity_ladder: LadderRung[];
	monthly_cashflows: MonthFlow[];
	ssb_held: number;
	ssb_limit: number;
}

export const KINDS: Kind[] = ["tbill", "ssb", "sgs"];

export const KIND_LABEL: Record<Kind, string> = {
	tbill: "T-bill",
	ssb: "Savings Bond",
	sgs: "SGS bond",
};

export const FUNDING_LABEL: Record<Funding, string> = {
	cash: "Cash",
	srs: "SRS",
	cpf_oa: "CPF OA",
};

export const STATUS_LABEL: Record<Status, string> = {
	pending: "Pending",
	active: "Active",
	matured: "Matured",
	redeemed: "Redeemed",
};

export interface SsbIssue {
	issue_month: string;
	issue_code: string | null;
	issue_date: string | null;
	announce_date: string | null;
	last_day_to_apply: string | null;
	coupons: number[];
	average_returns: number[];
}

export interface SsbRange {
	confidence: "low" | "medium" | "high";
	remaining_days: number;
	yields_low: number[];
	yields_high: number[];
	coupons_low: number[];
	coupons_high: number[];
	average_returns_low: number[];
	average_returns_high: number[];
}

export interface MasTranche {
	issue_date: string;
	auction_date: string | null;
	cutoff_yield: number | null;
	cutoff_price: number | null;
}

export interface MasLookup {
	kind: Kind;
	issue_code: string;
	issue_date: string;
	maturity_date: string;
	cutoff_yield: number | null;
	coupon_rate: number | null;
	tranches: MasTranche[];
	rates: number[] | null;
}

export interface SsbSwitch {
	years: number;
	keep: number;
	switch: number;
}

export interface SsbCompareRow {
	holding_id: string;
	issue_code: string;
	note: string;
	outstanding: number;
	projected: SsbSwitch;
	projected_low: number | null;
	projected_high: number | null;
	open: SsbSwitch | null;
}

export interface SsbProjection {
	reference_month: string;
	latest_data: string;
	days_of_data: number;
	days_in_month: number;
	average_yields: [number, number, number, number];
	month_to_date_yields: [number, number, number, number];
	range: SsbRange | null;
	daily: { date: string; y1: number; y2: number; y5: number; y10: number }[];
	projected: SsbIssue;
	already_announced: boolean;
	latest_announced: SsbIssue | null;
}

/** What the SSBs you hold earn if kept `years` more years from the projected issue's date. */
export interface SsbCurvePoint {
	years: number;
	yield: number;
	/** Face value counted: all the SSBs held on the start date. */
	face: number;
	/** The part of `face` that matures within `years`, counted to maturity. */
	to_maturity: number;
}

/** The holdings' remaining payments valued on the latest SGS curve. */
export interface NpvReport {
	curve_date: string;
	/** The curve's points, shortest first: each benchmark at the years its bond has left. */
	curve: {
		/** MAS's label, years. */
		tenor: number;
		years: number;
		/** % p.a. */
		yield_pct: number;
		/** The bond the benchmark was matched to. */
		issue_code: string | null;
	}[];
	value: number;
	npv: number;
	holdings: {
		holding_id: string;
		issue_code: string;
		kind: Kind;
		value: number;
		npv: number;
	}[];
}

export interface SsbPortfolioCurve {
	from: string | null;
	points: SsbCurvePoint[];
}

export type KeyKind =
	"ssb_open" | "ssb_close" | "tbill_auction" | "sgs_auction";

/** An SSB application window or a T-bill or SGS bond auction. */
export interface KeyDate {
	date: string;
	kind: KeyKind;
	title: string;
	issue_code: string | null;
	issue_date: string | null;
	/** Last day to apply through a bank, by 9pm. Null for an SSB's opening. */
	apply_by: string | null;
	/** Announced by MAS; otherwise expected from MAS's usual cadence. */
	confirmed: boolean;
}

export interface KeyCalendar {
	today: string;
	/** An SSB open for applications today. */
	ssb_open_now: KeyDate | null;
	dates: KeyDate[];
}
