// The sample portfolio's way in (a button on the empty pages) and way out (a bar above every
// page while it shows). The sample lives apart from the visitor's own holdings: see api.ts.

import { SAMPLE_EVENT, sample } from "./api";
import { h, toast } from "./dom";

/** "Look around with a sample portfolio", for a page with no holdings. */
export function sampleButton(): HTMLElement {
	return h(
		"button",
		{
			class: "btn",
			onclick: () =>
				sample.start().catch((e) => toast((e as Error).message, "error")),
		},
		"See a sample portfolio",
	);
}

/** The bar shown while the sample is on, with the way out; hidden otherwise. */
export function sampleBar(): HTMLElement {
	const bar = h(
		"div",
		{ class: "sample-bar", role: "status" },
		h(
			"p",
			{},
			h("strong", {}, "Sample portfolio. "),
			"Try anything: changes here aren't kept, and your own holdings aren't touched.",
		),
		h("button", { class: "btn", onclick: () => sample.exit() }, "Exit sample"),
	);
	const sync = () => {
		bar.hidden = !sample.active();
	};
	window.addEventListener(SAMPLE_EVENT, sync);
	sync();
	return bar;
}
