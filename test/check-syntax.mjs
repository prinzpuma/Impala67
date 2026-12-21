import { execFile } from "node:child_process";
import { readdir } from "node:fs/promises";
import { availableParallelism } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

const TARGET_DIRS = ["web", "server"];
const run = promisify(execFile);

const files = [];
for (const dir of TARGET_DIRS) {
	for (const entry of await readdir(dir, { withFileTypes: true, recursive: true })) {
		if (entry.isFile() && entry.name.endsWith(".js")) files.push(join(entry.parentPath, entry.name));
	}
}

// Mehrere Prüfungen gleichzeitig: `node --check` nimmt nur eine Datei je Aufruf.
const queue = [...files];
let errors = 0;
async function worker() {
	for (let file = queue.pop(); file; file = queue.pop()) {
		try {
			await run(process.execPath, ["--check", file]);
		} catch (e) {
			console.error(`Syntax error in ${file}:\n${e.stderr || e.message}`);
			errors++;
		}
	}
}
await Promise.all(Array.from({ length: Math.min(8, availableParallelism()) }, worker));

if (errors > 0) {
	console.error(`Found ${errors} syntax error(s) across ${files.length} files.`);
	process.exit(1);
}
console.log(`All ${files.length} JavaScript files passed syntax check.`);
