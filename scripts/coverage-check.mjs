// The Rust half of the coverage gate (`npm run build`): reads the report of `cargo llvm-cov` and fails below 80% of the
// lines bcui adds to GPUI or changes in it. GPUI's own lines don't count. Which ones are mine is the difference to the
// commit `GPUI <version>` (BCUI.md, "Branches and tags"), with the version from package.json. A system compiles only
// its own backend, so Windows and macOS each judge the patches that run there.
//
//     node scripts/coverage-check.mjs target/llvm-cov.lcov

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { relative } from 'node:path';
import { pathToFileURL } from 'node:url';

export const FLOOR = 80;

/** The lines of each file a diff without context (`git diff -U0`) adds, as [first, last]. */
export function addedLines(diff) {
    const added = new Map();
    let ranges = [];
    for (const line of diff.split('\n')) {
        const file = /^\+\+\+ b\/(.*?)\t?$/.exec(line);
        if (file) {
            ranges = [];
            added.set(file[1], ranges);
            continue;
        }
        const hunk = /^@@ -\S+ \+(\d+)(?:,(\d+))? @@/.exec(line);
        if (!hunk) continue;
        const [first, count] = [Number(hunk[1]), Number(hunk[2] ?? 1)];
        if (count > 0) ranges.push([first, first + count - 1]);
    }
    return added;
}

/** How often each line of a file ran, from a report in the format of lcov. */
export function executions(lcov) {
    const files = new Map();
    let lines = new Map();
    for (const record of lcov.split(/\r?\n/)) {
        if (record.startsWith('SF:')) {
            lines = new Map();
            files.set(record.slice('SF:'.length), lines);
        } else if (record.startsWith('DA:')) {
            const [line, times] = record.slice('DA:'.length).split(',').map(Number);
            lines.set(line, times);
        }
    }
    return files;
}

/** The verdict: lines of text, and whether the floor held. */
export function check(added, files) {
    const counted = [];
    for (const [path, ranges] of added) {
        const mine = [...(files.get(path) ?? [])].filter(([line]) =>
            ranges.some(([first, last]) => first <= line && line <= last),
        );
        if (mine.length === 0) continue;
        counted.push({
            path,
            count: mine.length,
            missed: mine.filter(([, times]) => times === 0).map(([line]) => line),
        });
    }
    if (counted.length === 0) return { ok: false, lines: ['FAIL: no line of bcui is in the report'] };
    const count = counted.reduce((sum, file) => sum + file.count, 0);
    const missed = counted.reduce((sum, file) => sum + file.missed.length, 0);
    const percent = (100 * (count - missed)) / count;
    const ok = percent >= FLOOR;
    const lines = [
        `${ok ? 'ok' : 'FAIL'}: bcui's own lines in ${counted.length} files: ${percent.toFixed(2)}% of ${count} (at least ${FLOOR}%)`,
    ];
    if (!ok) lines.push(...counted.filter((file) => file.missed.length > 0).map(told));
    return { ok, lines };
}

function told({ path, count, missed }) {
    return `  ${path}: ${missed.length} of ${count} never ran: ${missed.join(', ')}`;
}

function git(...args) {
    return execFileSync('git', args, { encoding: 'utf8', maxBuffer: 2 ** 28 });
}

/** What bcui adds, with the changes that aren't committed yet. */
export function ownLines(version) {
    const release = git('log', '-1', '--format=%H', `--grep=^GPUI ${version.replaceAll('.', '\\.')}$`).trim();
    if (!release) throw new Error(`no commit "GPUI ${version}" in the history: a shallow clone lacks it`);
    const added = addedLines(
        git('diff', '--no-ext-diff', '--no-color', '--no-renames', '-U0', release, '--', 'crates'),
    );
    for (const path of git('ls-files', '--others', '--exclude-standard', '--', 'crates').split('\n').filter(Boolean)) {
        added.set(path, [[1, Infinity]]);
    }
    return added;
}

/** Returns the exit code. */
export function run(
    argv,
    {
        read = (path) => readFileSync(path, 'utf8'),
        own = ownLines,
        write = (text) => process.stdout.write(text),
        root = process.cwd(),
    } = {},
) {
    const [report] = argv;
    if (!report) {
        write('FAIL coverage: usage: node scripts/coverage-check.mjs <report.lcov>\n');
        return 1;
    }
    const files = new Map(
        [...executions(read(report))].map(([path, lines]) => [relative(root, path).replaceAll('\\', '/'), lines]),
    );
    const { ok, lines } = check(own(JSON.parse(read('package.json')).version), files);
    write(`${lines.join('\n')}\n`);
    return ok ? 0 : 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    process.exitCode = run(process.argv.slice(2));
}
