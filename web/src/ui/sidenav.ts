// The sidebar every page has (the shell renders an empty <aside id="app-side">): the current part's sections.
// Each page fills it with its own items and says which one is current.

import { h } from "./dom";

export interface SideItem {
	id: string;
	label: string;
	href: string;
}

export interface SideNav {
	/** Mark one item as the current one (or none). */
	setCurrent(id: string | null): void;
}

/** Fill the sidebar with `items` under a `title`, calling `onPick` (if given) when one is clicked. */
export function mountSideNav(
	title: string,
	items: SideItem[],
	onPick?: (item: SideItem, ev: MouseEvent) => void,
): SideNav {
	const side = document.getElementById("app-side");
	const links = new Map<string, HTMLAnchorElement>();
	const list = h(
		"ul",
		{},
		items.map((it) => {
			const a = h("a", { href: it.href, "data-id": it.id }, it.label);
			if (onPick) a.addEventListener("click", (ev) => onPick(it, ev));
			links.set(it.id, a);
			return h("li", {}, a);
		}),
	);
	side?.replaceChildren(
		h(
			"nav",
			{ class: "side-nav", "aria-label": title },
			h("p", { class: "side-title" }, title),
			list,
		),
	);
	return {
		setCurrent(id) {
			for (const [key, a] of links) {
				if (key === id) {
					a.setAttribute("aria-current", "true");
					// On narrow screens the sidebar is a row that scrolls sideways: keep the current item in it.
					// (Not scrollIntoView, which could also scroll the page.)
					if (list.scrollWidth > list.clientWidth)
						list.scrollLeft = a.offsetLeft - list.offsetLeft - 16;
				} else a.removeAttribute("aria-current");
			}
		},
	};
}
