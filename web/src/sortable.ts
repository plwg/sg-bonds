import { h } from "./dom";

type Dir = "ascending" | "descending";
type State = { col: number; label: string; dir: Dir };

/** Sort state per table key, so a re-rendered table keeps its order. */
const states = new Map<string, State>();

const MONTHS: Record<string, number> = {
	jan: 0,
	feb: 1,
	mar: 2,
	apr: 3,
	may: 4,
	jun: 5,
	jul: 6,
	aug: 7,
	sep: 8,
	oct: 9,
	nov: 10,
	dec: 11,
};

type Key =
	{ kind: "empty" } | { kind: "num"; n: number } | { kind: "str"; s: string };

/**
 * The value a cell sorts by: its `data-sort` attribute if set, else its text.
 * Understands "$5,000", "3.25%", "−0.97%" and "1 Dec 2026"; "—" and blank are empty.
 */
function sortKey(cell: HTMLTableCellElement | undefined): Key {
	if (!cell) return { kind: "empty" };
	const raw = (cell.dataset.sort ?? cell.textContent ?? "").trim();
	if (raw === "" || raw.startsWith("—")) return { kind: "empty" };
	if (/^\d{4}-\d{2}-\d{2}$/.test(raw)) {
		return { kind: "num", n: Date.parse(`${raw}T00:00:00Z`) };
	}
	const date = /^(\d{1,2}) ([A-Za-z]{3})[a-z]* (\d{4})/.exec(raw);
	if (date) {
		const m = MONTHS[(date[2] ?? "").toLowerCase()];
		if (m !== undefined) {
			return {
				kind: "num",
				n: Date.UTC(Number(date[3]), m, Number(date[1])),
			};
		}
	}
	const num = /^([+\-−])?\s*(?:S?\$)?\s*(\d[\d,]*(?:\.\d+)?|\.\d+)/.exec(raw);
	if (num) {
		const n = Number((num[2] ?? "").replaceAll(",", ""));
		if (Number.isFinite(n)) {
			return { kind: "num", n: num[1] && num[1] !== "+" ? -n : n };
		}
	}
	return { kind: "str", s: raw };
}

const collator = new Intl.Collator("en-SG", {
	numeric: true,
	sensitivity: "base",
});

function compare(a: Key, b: Key): number {
	if (a.kind === "num" && b.kind === "num") return a.n - b.n;
	if (a.kind === "num") return -1;
	if (b.kind === "num") return 1;
	if (a.kind === "str" && b.kind === "str") return collator.compare(a.s, b.s);
	return 0;
}

/**
 * Let the user sort a table by clicking its column headers: ascending, then
 * descending, then back to the original order. Each tbody is sorted on its own,
 * and rows with class "group" stay put, so the rows under each group header are
 * sorted within that group. Headers with no text are left alone.
 */
export function makeSortable(
	table: HTMLTableElement,
	key: string,
): HTMLTableElement {
	const headRow = table.tHead?.rows[table.tHead.rows.length - 1];
	if (!headRow) return table;
	const headers = [...headRow.cells];
	const original = new Map<HTMLTableSectionElement, HTMLTableRowElement[]>();
	for (const body of table.tBodies) original.set(body, [...body.rows]);

	const buttons: (HTMLSpanElement | null)[] = headers.map((th) => {
		const label = th.textContent?.trim() ?? "";
		if (label === "" || th.hasAttribute("data-nosort")) return null;
		const arrow = h("span", { class: "sort-arrow", "aria-hidden": "true" });
		const btn = h(
			"button",
			{ type: "button", class: "sort-btn" },
			...th.childNodes,
			arrow,
		);
		th.replaceChildren(btn);
		btn.addEventListener("click", () => {
			const col = headers.indexOf(th);
			const cur = states.get(key);
			if (cur?.col !== col) states.set(key, { col, label, dir: "ascending" });
			else if (cur.dir === "ascending") cur.dir = "descending";
			else states.delete(key);
			apply();
		});
		return arrow;
	});

	function apply() {
		let st = states.get(key);
		if (st && (st.col >= headers.length || label(st.col) !== st.label)) {
			// The columns changed since this state was saved.
			states.delete(key);
			st = undefined;
		}
		headers.forEach((th, i) => {
			const arrow = buttons[i];
			if (!arrow) return;
			if (st?.col === i) {
				th.setAttribute("aria-sort", st.dir);
				arrow.textContent = st.dir === "ascending" ? "↑" : "↓";
			} else {
				th.removeAttribute("aria-sort");
				arrow.textContent = "";
			}
		});
		for (const [body, rows] of original) {
			const out: HTMLTableRowElement[] = [];
			let segment: HTMLTableRowElement[] = [];
			const flush = () => {
				if (st) {
					const { col, dir } = st;
					const keyed = segment.map((r, i) => ({
						r,
						i,
						k: sortKey(r.cells[col]),
					}));
					keyed.sort((a, b) => {
						// Empty cells always go last, whichever the direction.
						const ae = a.k.kind === "empty";
						const be = b.k.kind === "empty";
						if (ae !== be) return ae ? 1 : -1;
						const c = compare(a.k, b.k);
						return (dir === "ascending" ? c : -c) || a.i - b.i;
					});
					out.push(...keyed.map((x) => x.r));
				} else {
					out.push(...segment);
				}
				segment = [];
			};
			for (const r of rows) {
				if (r.classList.contains("group")) {
					flush();
					out.push(r);
				} else {
					segment.push(r);
				}
			}
			flush();
			body.replaceChildren(...out);
		}
	}

	function label(i: number) {
		return headers[i]?.textContent?.replace(/[↑↓]$/, "").trim() ?? "";
	}

	table.classList.add("sortable");
	if (states.has(key)) apply();
	return table;
}
