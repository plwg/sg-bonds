// A tiny hyperscript helper, the DOM-building style of every app's client code.

export type Child = Node | string | number | null | undefined | false;
export type Attrs = Record<
	string,
	string | number | boolean | EventListener | null | undefined
>;

/** h("div", { class: "x", onclick: fn }, "text", child): an element with attributes, listeners and children. */
export function h<K extends keyof HTMLElementTagNameMap>(
	tag: K,
	attrs: Attrs = {},
	...children: (Child | Child[])[]
): HTMLElementTagNameMap[K] {
	const el = document.createElement(tag);
	for (const [k, v] of Object.entries(attrs)) {
		if (v === null || v === undefined || v === false) continue;
		if (k.startsWith("on") && typeof v === "function") {
			el.addEventListener(k.slice(2), v);
		} else if (v === true) {
			el.setAttribute(k, "");
		} else {
			el.setAttribute(k, String(v));
		}
	}
	for (const c of children.flat()) {
		if (c === null || c === undefined || c === false) continue;
		el.append(c instanceof Node ? c : String(c));
	}
	return el;
}
