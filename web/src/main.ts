import { masFetchedAt, SAMPLE_EVENT } from "./api";
import { h } from "./dom";
import { sampleBar } from "./sample";
import { mountSideNav } from "./ui/sidenav";
import { initTheme, toggleTheme } from "./ui/theme";
import { cashflowsView } from "./views/cashflows";
import { dashboardView } from "./views/dashboard";
import { holdingsView } from "./views/holdings";
import { keyDatesView } from "./views/keyDates";
import { ssbView } from "./views/ssb";

initTheme();
document.getElementById("theme-btn")?.addEventListener("click", toggleTheme);

type View = (root: HTMLElement) => Promise<void>;

const routes: { path: string; label: string; view: View }[] = [
	{ path: "/", label: "Portfolio", view: dashboardView },
	{ path: "/holdings", label: "Holdings", view: holdingsView },
	{ path: "/cashflows", label: "Cashflows", view: cashflowsView },
	{ path: "/ssb", label: "Next SSB", view: ssbView },
	{ path: "/dates", label: "Key dates", view: keyDatesView },
];

const view = h("div", {});
const side = mountSideNav(
	"SG Bonds",
	routes.map((r) => ({ id: r.path, label: r.label, href: `#${r.path}` })),
);
const dataNote = h("span", {});

function footCol(title: string, text: string) {
	return h("div", {}, h("h2", {}, title), h("p", {}, text));
}
document
	.querySelector(".app-main")
	?.append(
		h("main", { id: "main" }, sampleBar(), view),
		h(
			"footer",
			{ class: "site-foot" },
			h(
				"div",
				{ class: "site-foot-cols" },
				footCol(
					"Your data",
					"Saved only in this browser; nothing is sent anywhere. Back it up with Export on the Holdings tab.",
				),
				footCol(
					"Not advice",
					"An independent project, not affiliated with MAS or any bank. For information only. Projected rates and expected dates are estimates: check with MAS and your bank before acting.",
				),
				footCol(
					"Source",
					"Rates, auctions and yields from MAS's public statistics, refreshed every few hours.",
				),
			),
			h(
				"p",
				{ class: "site-foot-line" },
				dataNote,
				h("a", { href: "https://github.com/plwg/sg-bonds" }, "Source code"),
				" · MIT licence",
			),
		),
	);

async function render() {
	const path = location.hash.replace(/^#/, "") || "/";
	const route = routes.find((r) => r.path === path) ?? routes[0];
	if (!route) return;
	side.setCurrent(route.path);
	document.title = `${route.label} · SG Bonds`;
	view.replaceChildren(h("p", { class: "muted loading" }, "Loading…"));
	try {
		await route.view(view);
	} catch (e) {
		view.replaceChildren(
			h(
				"div",
				{ class: "empty-state" },
				h("h2", {}, "Couldn't load data"),
				h("p", { class: "muted" }, (e as Error).message),
				h("button", { class: "btn", onclick: () => void render() }, "Retry"),
			),
		);
	}
	if (masFetchedAt)
		dataNote.textContent = `MAS data fetched ${new Date(masFetchedAt).toLocaleString("en-SG", { dateStyle: "medium", timeStyle: "short" })} · `;
}

// render shows its own errors on the page, so nothing is left to catch.
window.addEventListener("hashchange", () => void render());
window.addEventListener(SAMPLE_EVENT, () => void render());
void render();
