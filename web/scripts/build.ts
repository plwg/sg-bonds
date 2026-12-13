// Build the static site into dist/: the page, one JS bundle, one stylesheet, the WebAssembly core
// and the MAS data. `bun scripts/build.ts` (the wasm and data must be built first: see README).
// `--serve` then serves dist/ on 127.0.0.1:4173 for a local look.

import {
	copyFileSync,
	existsSync,
	mkdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { join, resolve } from "node:path";

const WEB = resolve(import.meta.dir, "..");
const SRC = join(WEB, "src");
const DIST = join(WEB, "dist");

for (const f of ["wasm/sgbonds.js", "wasm/sgbonds_bg.wasm"])
	if (!existsSync(join(SRC, f)))
		throw new Error(`missing src/${f}: build the wasm first`);
const data = join(WEB, "public", "data", "mas.json");
if (!existsSync(data))
	throw new Error("missing public/data/mas.json: run the fetch first");

rmSync(DIST, { recursive: true, force: true });
mkdirSync(join(DIST, "data"), { recursive: true });

const out = await Bun.build({
	entrypoints: [join(SRC, "main.ts")],
	outdir: DIST,
	naming: "app.js",
	minify: true,
	target: "browser",
	format: "esm",
});
if (!out.success) {
	for (const l of out.logs) console.error(l);
	process.exit(1);
}

const css = ["ui/tokens.css", "ui/ui.css", "bonds.css", "site.css"]
	.map((f) => readFileSync(join(SRC, f), "utf8"))
	.join("\n");
writeFileSync(join(DIST, "app.css"), css);
copyFileSync(join(SRC, "index.html"), join(DIST, "index.html"));
copyFileSync(
	join(SRC, "wasm", "sgbonds_bg.wasm"),
	join(DIST, "sgbonds_bg.wasm"),
);
copyFileSync(data, join(DIST, "data", "mas.json"));
// Serve files as they are (no Jekyll on GitHub Pages).
writeFileSync(join(DIST, ".nojekyll"), "");
console.log("built dist/");

if (process.argv.includes("--serve")) {
	const server = Bun.serve({
		hostname: "127.0.0.1",
		port: 4173,
		async fetch(req) {
			const path = new URL(req.url).pathname.replace(/\/$/, "/index.html");
			const file = Bun.file(join(DIST, path));
			return (await file.exists())
				? new Response(file)
				: new Response("not found", { status: 404 });
		},
	});
	console.log(`serving http://${server.hostname}:${server.port}/`);
}
