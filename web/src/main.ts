import { masFetchedAt } from "./api";
import { h } from "./dom";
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
document
	.querySelector(".app-main")
	?.append(
		h("main", { id: "main" }, view),
		h(
			"footer",
			{ class: "site-foot muted small" },
			h(
				"p",
				{},
				"Your holdings are saved only in this browser: nothing is sent anywhere. Use Export on the Holdings tab to back them up or move them to another device.",
			),
			h(
				"p",
				{},
				h("strong", {}, "Disclaimer. "),
				"SG Bonds is an independent project, not affiliated with or endorsed by the Monetary Authority of Singapore (MAS), the Singapore Government or any bank. It is for information only and is not financial advice or a recommendation to buy, sell, hold or switch any security. Figures may be wrong or out of date; projected SSB rates and expected dates are estimates. Check with MAS and your bank before acting.",
			),
			h(
				"p",
				{},
				"Data: MAS public statistics. ",
				dataNote,
				" ",
				h("a", { href: "https://github.com/plwg/sg-bonds" }, "Source code"),
				" (MIT licence).",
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
				h("button", { class: "btn", onclick: () => render() }, "Retry"),
			),
		);
	}
	if (masFetchedAt)
		dataNote.textContent = `Data fetched ${new Date(masFetchedAt).toLocaleString("en-SG", { dateStyle: "medium", timeStyle: "short" })}.`;
}

window.addEventListener("hashchange", render);
render();
