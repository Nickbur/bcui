import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { addedLines, check, executions, ownLines, run } from './coverage-check.mjs';

/** A report in which the lines of each file ran as often as told. */
function report(files) {
    return Object.entries(files)
        .map(([path, times]) => `SF:${path}\n${times.map((n, at) => `DA:${at + 1},${n}\n`).join('')}end_of_record\n`)
        .join('');
}

const times = (count, n) => Array(count).fill(n);

describe('addedLines', () => {
    it('takes the lines a diff adds and leaves out those it only deletes', () => {
        const diff = [
            'diff --git a/crates/gpui/src/style.rs b/crates/gpui/src/style.rs',
            '--- a/crates/gpui/src/style.rs',
            '+++ b/crates/gpui/src/style.rs',
            '@@ -10,0 +11,3 @@ impl Style {',
            '+a',
            '+b',
            '+c',
            '@@ -20,2 +23 @@',
            '-d',
            '-e',
            '+f',
            '@@ -40,2 +43,0 @@',
            '-g',
            '-h',
            '--- /dev/null',
            '+++ b/crates/gpui/src/new.rs',
            '@@ -0,0 +1,2 @@',
            '+i',
            '+j',
        ].join('\n');
        expect([...addedLines(diff)]).toEqual([
            [
                'crates/gpui/src/style.rs',
                [
                    [11, 13],
                    [23, 23],
                ],
            ],
            ['crates/gpui/src/new.rs', [[1, 2]]],
        ]);
    });
});

describe('executions', () => {
    it('reads how often each line ran, with the line ends of both systems', () => {
        const files = executions(
            'SF:C:\\bcui\\a.rs\r\nFN:3,main\r\nDA:3,2\r\nDA:4,0\r\nend_of_record\r\nSF:b.rs\nDA:1,1\n',
        );
        expect([...files.get('C:\\bcui\\a.rs')]).toEqual([
            [3, 2],
            [4, 0],
        ]);
        expect([...files.get('b.rs')]).toEqual([[1, 1]]);
    });
});

describe('check', () => {
    it("doesn't count what GPUI brought and lines without code", () => {
        const added = new Map([
            ['mine.rs', [[3, 4]]],
            ['mine.metal', [[1, 50]]],
        ]);
        const files = executions(report({ 'mine.rs': [0, 0, 1, 1, 0], 'theirs.rs': times(90, 0) }));
        expect(check(added, files)).toEqual({
            ok: true,
            lines: ["ok: bcui's own lines in 1 files: 100.00% of 2 (at least 80%)"],
        });
    });

    it('holds at the floor and fails below it, naming the lines that never ran', () => {
        const added = new Map([['a.rs', [[1, Infinity]]]]);
        expect(check(added, executions(report({ 'a.rs': [...times(8, 1), 0, 0] }))).ok).toBe(true);
        expect(check(added, executions(report({ 'a.rs': [...times(7, 1), 0, 0, 0] })))).toEqual({
            ok: false,
            lines: [
                "FAIL: bcui's own lines in 1 files: 70.00% of 10 (at least 80%)",
                '  a.rs: 3 of 10 never ran: 8, 9, 10',
            ],
        });
    });

    it('fails when the report and the patches have nothing in common', () => {
        expect(check(new Map([['a.rs', [[1, 2]]]]), new Map()).ok).toBe(false);
    });
});

describe('ownLines', () => {
    const before = process.cwd();
    let folder;
    afterEach(() => {
        process.chdir(before);
        rmSync(folder, { recursive: true, force: true });
    });

    function repository() {
        folder = mkdtempSync(join(tmpdir(), 'bcui-coverage-'));
        process.chdir(folder);
        mkdirSync('crates');
        const git = (...args) =>
            execFileSync('git', ['-c', 'user.name=Iryna', '-c', 'user.email=i@example.com', ...args]);
        git('init', '--quiet');
        const commit = (message) => {
            git('add', '--all');
            git('commit', '--quiet', '--no-verify', '--message', message);
        };
        return { commit };
    }

    it('compares with the last release, and takes what is not committed yet', () => {
        const { commit } = repository();
        writeFileSync('crates/a.rs', 'old\n');
        commit('GPUI 0.2.0');
        writeFileSync('crates/a.rs', 'one\ntwo\n');
        commit('GPUI 0.3.0');
        writeFileSync('crates/a.rs', 'one\nmine\ntwo\n');
        commit('feat: something after GPUI 0.3.0');
        writeFileSync('crates/a.rs', 'one\nmine\ntwo\nmine too\n');
        writeFileSync('crates/new.rs', 'all mine\n');
        writeFileSync('outside.rs', 'not in the report\n');
        expect([...ownLines('0.3.0')]).toEqual([
            [
                'crates/a.rs',
                [
                    [2, 2],
                    [4, 4],
                ],
            ],
            ['crates/new.rs', [[1, Infinity]]],
        ]);
        expect(() => ownLines('0.4.0')).toThrow('no commit "GPUI 0.4.0"');
    });
});

describe('run', () => {
    function told(argv, files) {
        let text = '';
        const code = run(argv, {
            read: (path) => (path === 'package.json' ? '{ "version": "0.3.0" }' : report(files)),
            own: (version) => new Map([['crates/a.rs', version === '0.3.0' ? [[1, 10]] : []]]),
            write: (part) => (text += part),
            root: '/bcui',
        });
        return { code, text };
    }

    it('finds the files of the report in the repository', () => {
        const { code, text } = told(['report.lcov'], { '/bcui/crates/a.rs': times(10, 1) });
        expect(text).toContain('100.00% of 10');
        expect(code).toBe(0);
    });

    it('returns 1 below the floor and without a report', () => {
        expect(told(['report.lcov'], { '/bcui/crates/a.rs': times(10, 0) }).code).toBe(1);
        expect(told([], {})).toEqual({
            code: 1,
            text: 'FAIL coverage: usage: node scripts/coverage-check.mjs <report.lcov>\n',
        });
    });
});
