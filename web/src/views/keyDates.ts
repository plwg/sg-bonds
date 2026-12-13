import { api } from "../api";
import { h } from "../dom";
import { keyDatesCard, keyDatesReminder } from "../keyDates";

export async function keyDatesView(root: HTMLElement): Promise<void> {
	const cal = await api.calendar(60);
	root.replaceChildren(
		h("div", { class: "page-head" }, h("h1", {}, "Key dates")),
		...[keyDatesReminder(cal), keyDatesCard(cal)].filter(
			(el): el is HTMLElement => el !== null,
		),
	);
}
