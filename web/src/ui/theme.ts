// The light/dark switch (the ◐ button). The CSS (tokens.css)
// follows the OS setting unless <html data-theme="light|dark"> overrides it. The choice is kept in
// localStorage, and index.html applies it before the first paint.

const KEY = "theme";
type Theme = "light" | "dark";

function apply(t: string | null) {
	if (t === "light" || t === "dark") document.documentElement.dataset.theme = t;
	else delete document.documentElement.dataset.theme;
}

function isDark(): boolean {
	const t = document.documentElement.dataset.theme;
	return t ? t === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
}

/** Apply the saved choice now, and follow changes made in another tab. Call as early as possible. */
export function initTheme() {
	try {
		apply(localStorage.getItem(KEY));
	} catch {
		// Storage unavailable; follow the OS setting.
	}
	window.addEventListener("storage", (ev: StorageEvent) => {
		if (ev.key === KEY) apply(ev.newValue);
	});
}

/** Flip between light and dark and remember the choice. */
export function toggleTheme() {
	const next: Theme = isDark() ? "light" : "dark";
	apply(next);
	try {
		localStorage.setItem(KEY, next);
	} catch {
		// Not saved; the choice lasts until reload.
	}
}
