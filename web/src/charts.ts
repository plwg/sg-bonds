import { h, s } from "./dom";
import { makeSortable } from "./sortable";

export interface Series {
	key: string;
	label: string;
	values: number[];
}

export interface StackedBarOptions {
	categories: string[];
	series: Series[];
	format: (n: number) => string;
	axisFormat: (n: number) => string;
	height?: number;
	label: string;
	/** The tooltip's title for column i (default: its category). */
	title?: (i: number) => string;
	/** Show the legend (default true); a single series is named by its card instead. */
	legend?: boolean;
}

function niceTicks(max: number, count = 4): number[] {
	if (max <= 0) return [0];
	const raw = max / count;
	const mag = 10 ** Math.floor(Math.log10(raw));
	const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((x) => x >= raw);
	const st = step ?? raw;
	const ticks: number[] = [];
	for (let v = 0; v <= max + st * 0.999; v += st) ticks.push(v);
	return ticks;
}

/** Top-rounded bar path (rounded only at the data end, square at the baseline). */
function barPath(x: number, y: number, w: number, hgt: number, r: number) {
	const rr = Math.min(r, w / 2, hgt);
	return [
		`M${x},${y + hgt}`,
		`V${y + rr}`,
		`Q${x},${y} ${x + rr},${y}`,
		`H${x + w - rr}`,
		`Q${x + w},${y} ${x + w},${y + rr}`,
		`V${y + hgt}`,
		"Z",
	].join(" ");
}

export function legend(series: { key: string; label: string }[]) {
	return h(
		"ul",
		{ class: "legend" },
		series.map((x) =>
			h(
				"li",
				{},
				h("span", { class: `swatch bg-${x.key}`, "aria-hidden": "true" }),
				x.label,
			),
		),
	);
}

function dataTable(o: StackedBarOptions) {
	const totals = o.categories.map((_, i) =>
		o.series.reduce((acc, x) => acc + (x.values[i] ?? 0), 0),
	);
	return h(
		"details",
		{ class: "table-view" },
		h("summary", {}, "Show data table"),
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
							h("th", {}, ""),
							o.series.map((x) => h("th", { class: "num" }, x.label)),
							h("th", { class: "num" }, "Total"),
						),
					),
					h(
						"tbody",
						{},
						o.categories.map((c, i) =>
							h(
								"tr",
								{},
								h("th", { scope: "row" }, c),
								o.series.map((x) =>
									h("td", { class: "num" }, o.format(x.values[i] ?? 0)),
								),
								h("td", { class: "num" }, o.format(totals[i] ?? 0)),
							),
						),
					),
				),
				`data:${o.label}`,
			),
		),
	);
}

/** Responsive stacked column chart with a per-column hover tooltip. */
export function stackedBars(o: StackedBarOptions): HTMLElement {
	const plot = h("div", { class: "plot" });
	const tip = h("div", { class: "tooltip", role: "presentation" });
	const root = h(
		"figure",
		{ class: "chart" },
		o.legend === false ? null : legend(o.series),
		plot,
		dataTable(o),
	);
	plot.append(tip);

	const totals = o.categories.map((_, i) =>
		o.series.reduce((acc, x) => acc + (x.values[i] ?? 0), 0),
	);
	const height = o.height ?? 240;

	const draw = () => {
		const width = Math.max(plot.clientWidth, 280);
		plot.querySelector("svg")?.remove();
		const m = { top: 8, right: 8, bottom: 26, left: 52 };
		const iw = width - m.left - m.right;
		const ih = height - m.top - m.bottom;
		const ticks = niceTicks(Math.max(...totals, 0));
		const yMax = ticks[ticks.length - 1] || 1;
		const y = (v: number) => m.top + ih - (v / yMax) * ih;
		const band = iw / Math.max(o.categories.length, 1);
		const bw = Math.max(Math.min(band * 0.68, 44), 3);

		const svg = s("svg", {
			width,
			height,
			viewBox: `0 0 ${width} ${height}`,
			role: "img",
			"aria-label": o.label,
		});

		for (const t of ticks) {
			svg.append(
				s("line", {
					class: t === 0 ? "axis" : "grid",
					x1: m.left,
					x2: width - m.right,
					y1: y(t),
					y2: y(t),
				}),
				s(
					"text",
					{ class: "tick", x: m.left - 8, y: y(t) + 4, "text-anchor": "end" },
					o.axisFormat(t),
				),
			);
		}

		const labelEvery = Math.ceil(o.categories.length / Math.floor(iw / 44));
		o.categories.forEach((cat, i) => {
			const cx = m.left + band * i + band / 2;
			const x = cx - bw / 2;
			const g = s("g", { class: "col" });
			const hover = s("rect", {
				class: "hover-band",
				x: m.left + band * i,
				y: m.top,
				width: band,
				height: ih,
			});
			g.append(hover);
			let base = 0;
			const visible = o.series.filter((x) => (x.values[i] ?? 0) > 0);
			visible.forEach((ser, j) => {
				const v = ser.values[i] ?? 0;
				const top = y(base + v);
				const bottom = y(base);
				const isTop = j === visible.length - 1;
				// 2px surface gap between stacked segments.
				const segH = Math.max(bottom - top - (j > 0 ? 2 : 0), 0.5);
				g.append(
					s("path", {
						class: `mark fill-${ser.key}`,
						d: isTop
							? barPath(x, top, bw, segH, 4)
							: `M${x},${top}h${bw}v${segH}h${-bw}Z`,
					}),
				);
				base += v;
			});
			if (i % labelEvery === 0) {
				svg.append(
					s(
						"text",
						{ class: "tick", x: cx, y: height - 8, "text-anchor": "middle" },
						cat,
					),
				);
			}
			g.addEventListener("pointerenter", () => {
				tip.replaceChildren(
					h("div", { class: "tip-title" }, o.title ? o.title(i) : cat),
					...o.series.map((ser) =>
						h(
							"div",
							{ class: "tip-row" },
							h("span", { class: `swatch bg-${ser.key}` }),
							h("span", {}, ser.label),
							h("span", { class: "num" }, o.format(ser.values[i] ?? 0)),
						),
					),
					h(
						"div",
						{ class: "tip-row total" },
						h("span", {}),
						h("span", {}, "Total"),
						h("span", { class: "num" }, o.format(totals[i] ?? 0)),
					),
				);
				tip.classList.add("show");
				const tw = tip.offsetWidth;
				const left =
					cx + band / 2 + 8 + tw > width
						? cx - band / 2 - tw - 8
						: cx + band / 2 + 8;
				tip.style.left = `${Math.max(left, 0)}px`;
				tip.style.top = `${m.top}px`;
			});
			g.addEventListener("pointerleave", () => tip.classList.remove("show"));
			svg.append(g);
		});
		plot.prepend(svg);
	};

	let lastWidth = 0;
	new ResizeObserver(() => {
		if (plot.clientWidth !== lastWidth) {
			lastWidth = plot.clientWidth;
			draw();
		}
	}).observe(plot);
	return root;
}

/** A single 100% horizontal bar showing shares, with a legend table beneath. */
export function shareBar(
	parts: { key: string; label: string; value: number; detail: string }[],
	format: (n: number) => string,
): HTMLElement {
	const total = parts.reduce((a, p) => a + p.value, 0);
	const nonzero = parts.filter((p) => p.value > 0);
	const bar = h(
		"div",
		{ class: "share-bar", role: "img", "aria-label": "Allocation" },
		nonzero.map((p) =>
			h("span", {
				class: `bg-${p.key}`,
				style: `flex-grow:${p.value}`,
				title: `${p.label}: ${format(p.value)} (${((p.value / total) * 100).toFixed(1)}%)`,
			}),
		),
	);
	if (total === 0) bar.classList.add("empty");
	return h(
		"div",
		{ class: "share" },
		bar,
		makeSortable(
			h(
				"table",
				{ class: "share-table" },
				h(
					"thead",
					{},
					h(
						"tr",
						{},
						h("th", {}, ""),
						h("th", { class: "num" }, "Value"),
						h("th", { class: "num" }, "Share"),
						h(
							"th",
							{
								class: "num",
								title: "Yield to maturity on remaining payments",
							},
							"YTM",
						),
					),
				),
				h(
					"tbody",
					{},
					parts.map((p) =>
						h(
							"tr",
							{},
							h(
								"td",
								{},
								h("span", {
									class: `swatch bg-${p.key}`,
									"aria-hidden": "true",
								}),
								p.label,
							),
							h("td", { class: "num" }, format(p.value)),
							h(
								"td",
								{ class: "num muted" },
								total > 0 ? `${((p.value / total) * 100).toFixed(1)}%` : "—",
							),
							h("td", { class: "num muted" }, p.detail),
						),
					),
				),
			),
			"allocation",
		),
	);
}

export interface LineSeries {
	key: string;
	label: string;
	/** One value per category; `null` where the series has no point (the line ends). */
	values: (number | null)[];
	dashed?: boolean;
	/** A short muted note under this series' label in the tooltip, per category. */
	note?: (i: number) => string | undefined;
}

export interface LineChartOptions {
	categories: string[];
	series: LineSeries[];
	/** A light band (e.g. a likely range) drawn under the series lines. */
	band?: { low: number[]; high: number[] };
	format: (n: number) => string;
	axisFormat: (n: number) => string;
	/** Tooltip title for a category. */
	title?: (i: number) => string;
	height?: number;
	label: string;
}

/** Ticks covering [min, max], not forced to start at zero. */
function rangeTicks(min: number, max: number, count = 4): number[] {
	if (!(max > min)) {
		const pad = Math.abs(min) * 0.1 || 1;
		return rangeTicks(min - pad, max + pad, count);
	}
	const raw = (max - min) / count;
	const mag = 10 ** Math.floor(Math.log10(raw));
	const st =
		[1, 2, 2.5, 5, 10].map((m) => m * mag).find((x) => x >= raw) ?? raw;
	const ticks: number[] = [];
	for (let v = Math.floor(min / st) * st; v <= max + st * 0.999; v += st)
		ticks.push(Number(v.toFixed(10)));
	return ticks;
}

function lineTable(o: LineChartOptions) {
	return h(
		"details",
		{ class: "table-view" },
		h("summary", {}, "Show data table"),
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
							h("th", {}, ""),
							o.series.map((x) => h("th", { class: "num" }, x.label)),
						),
					),
					h(
						"tbody",
						{},
						o.categories.map((c, i) =>
							h(
								"tr",
								{},
								h("th", { scope: "row" }, c),
								o.series.map((x) => {
									const v = x.values[i];
									return h(
										"td",
										{ class: "num" },
										v == null ? "—" : o.format(v),
									);
								}),
							),
						),
					),
				),
				`data:${o.label}`,
			),
		),
	);
}

/** Responsive line chart with a per-category hover tooltip listing every series. */
export function lineChart(o: LineChartOptions): HTMLElement {
	const plot = h("div", { class: "plot" });
	const tip = h("div", { class: "tooltip", role: "presentation" });
	const root = h(
		"figure",
		{ class: "chart" },
		legend(o.series),
		plot,
		lineTable(o),
	);
	plot.append(tip);
	const height = o.height ?? 240;
	const n = o.categories.length;
	const has = (v: number | null | undefined): v is number =>
		v != null && Number.isFinite(v);

	const draw = () => {
		const width = Math.max(plot.clientWidth, 280);
		plot.querySelector("svg")?.remove();
		const m = { top: 10, right: 12, bottom: 26, left: 52 };
		const iw = width - m.left - m.right;
		const ih = height - m.top - m.bottom;
		const all = [
			...o.series.flatMap((x) => x.values),
			...(o.band ? [...o.band.low, ...o.band.high] : []),
		].filter(has);
		const ticks = rangeTicks(Math.min(...all), Math.max(...all));
		const lo = ticks[0] ?? 0;
		const hi = ticks[ticks.length - 1] ?? 1;
		const y = (v: number) => m.top + ih - ((v - lo) / (hi - lo || 1)) * ih;
		const step = iw / Math.max(n, 1);
		const x = (i: number) => m.left + step * i + step / 2;

		const svg = s("svg", {
			width,
			height,
			viewBox: `0 0 ${width} ${height}`,
			role: "img",
			"aria-label": o.label,
		});
		for (const t of ticks) {
			svg.append(
				s("line", {
					class: t === lo ? "axis" : "grid",
					x1: m.left,
					x2: width - m.right,
					y1: y(t),
					y2: y(t),
				}),
				s(
					"text",
					{ class: "tick", x: m.left - 8, y: y(t) + 4, "text-anchor": "end" },
					o.axisFormat(t),
				),
			);
		}
		const labelEvery = Math.ceil(n / Math.max(Math.floor(iw / 36), 1));
		o.categories.forEach((c, i) => {
			if (i % labelEvery === 0)
				svg.append(
					s(
						"text",
						{ class: "tick", x: x(i), y: height - 8, "text-anchor": "middle" },
						c,
					),
				);
		});

		if (o.band) {
			const { low, high } = o.band;
			const idx = o.categories
				.map((_, i) => i)
				.filter((i) => has(low[i]) && has(high[i]));
			if (idx.length > 1) {
				const top = idx.map((i) => `${x(i)},${y(high[i] ?? 0)}`);
				const bottom = [...idx]
					.reverse()
					.map((i) => `${x(i)},${y(low[i] ?? 0)}`);
				svg.append(
					s("path", {
						class: "line-band",
						d: `M${top.join("L")}L${bottom.join("L")}Z`,
					}),
				);
			}
		}

		for (const ser of o.series) {
			// Break the path at gaps so a series with missing points ends there.
			let d = "";
			let pen = false;
			ser.values.forEach((v, i) => {
				if (!has(v)) {
					pen = false;
					return;
				}
				d += `${pen ? "L" : "M"}${x(i)},${y(v)}`;
				pen = true;
			});
			svg.append(
				s("path", {
					class: `line line-${ser.key}${ser.dashed ? " dashed" : ""}`,
					d,
				}),
			);
			ser.values.forEach((v, i) => {
				if (has(v))
					svg.append(
						s("circle", {
							class: `dot line-${ser.key}`,
							cx: x(i),
							cy: y(v),
							r: 3,
						}),
					);
			});
		}

		const guide = s("line", {
			class: "guide",
			x1: 0,
			x2: 0,
			y1: m.top,
			y2: m.top + ih,
		});
		svg.append(guide);
		o.categories.forEach((c, i) => {
			const hover = s("rect", {
				class: "hover-band",
				x: m.left + step * i,
				y: m.top,
				width: step,
				height: ih,
			});
			// One row per series with a point here, highest first so the rows read in the
			// same order as the lines; a series' note sits under its own label.
			const fill = () => {
				const rows = o.series
					.flatMap((ser) => {
						const v = ser.values[i];
						return has(v) ? [{ ser, v }] : [];
					})
					.sort((a, b) => b.v - a.v);
				tip.replaceChildren(
					h("div", { class: "tip-title" }, o.title ? o.title(i) : c),
					...rows.map(({ ser, v }) => {
						const note = ser.note?.(i);
						return h(
							"div",
							{ class: "tip-row" },
							h("span", { class: `swatch bg-${ser.key}` }),
							h("span", {}, ser.label),
							h("span", { class: "num" }, o.format(v)),
							note ? h("span", { class: "tip-note" }, note) : null,
						);
					}),
				);
			};
			// Beside the hovered column, following the pointer up and down, inside the plot.
			const place = (ev: PointerEvent) => {
				const tw = tip.offsetWidth;
				const th = tip.offsetHeight;
				const gap = step / 2 + 8;
				const left = x(i) + gap + tw > width ? x(i) - gap - tw : x(i) + gap;
				const py = ev.clientY - plot.getBoundingClientRect().top;
				tip.style.left = `${Math.max(left, 0)}px`;
				tip.style.top = `${Math.max(0, Math.min(height - th, py - th / 2))}px`;
			};
			hover.addEventListener("pointerenter", (ev) => {
				guide.setAttribute("x1", String(x(i)));
				guide.setAttribute("x2", String(x(i)));
				plot.classList.add("hovering");
				fill();
				tip.classList.add("show");
				place(ev);
			});
			hover.addEventListener("pointermove", place);
			hover.addEventListener("pointerleave", () => {
				tip.classList.remove("show");
				plot.classList.remove("hovering");
			});
			svg.append(hover);
		});
		plot.prepend(svg);
	};

	let lastWidth = 0;
	new ResizeObserver(() => {
		if (plot.clientWidth !== lastWidth) {
			lastWidth = plot.clientWidth;
			draw();
		}
	}).observe(plot);
	return root;
}
