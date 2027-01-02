# Working on bcui

How this fork is put together, what each patch is for, and how to move it to a new GPUI release.

## Branches and tags

- Work happens in `develop`. `main` takes it through a pull request, and apps build from tags on `main`.
- The commit `GPUI <version>` holds the files of that GPUI release unchanged. The patches are commits on top of it. GPUI's
  own history stays in GPUI's repository.
- `v<version>-bcui.<n>` marks a state that apps build from. `n` starts at 1 for every GPUI version and grows by one with
  each change. A tag never moves.
- `upstream` is `https://github.com/zed-industries/gpui`, on my machine only. Nothing is pushed there. Its tags and
  branches never go to `origin`: push by name, never with `--tags` or `--all`.

## Patches

| Commit subject                                                   | Compare when a GPUI release                      |
| ---------------------------------------------------------------- | ------------------------------------------------ |
| `feat(windows): composite native views beneath GPUI content`     | has `NativeView` on Windows                      |
| `feat(macos): let the app answer a request to quit from outside` | lets an app refuse `applicationShouldTerminate:` |
| `fix(macos): report opening again an app that isn't in front`    | calls `on_reopen` for an app behind another one  |
| `test(renderers): read back the pixels around a native view`     | has `NativeView` on Windows                      |
| `feat(renderers): blur what is painted behind an element`        | has a backdrop blur                              |
| `test: stop tests from depending on a machine's speed`           | contains commit `7a328bd9`                       |
| `fix(gpui): lay out hover styles by the pointer's real position` | contains commit `941d56ef`                       |
| `chore: add bcui's own files`                                    | stays                                            |

### NativeView on Windows

GPUI 0.3.0 shows a native view on macOS only. A 3D view drawn by another renderer has to sit under GPUI menus and panels
on Windows as well. The patch is pull request 407 at commit `a05bcd67`, whydnxx is the author.

- It needs DirectComposition, so it doesn't work with `GPUI_DISABLE_DIRECT_COMPOSITION` set.
- Once a window has a native view, its child windows that aren't native views stop showing.
- The author hasn't tried it on Windows 10. Check it there before relying on it.
- One fix of mine is on top of the pull request: a dropped view that had the keyboard gives it back to the window. Without
  it the hidden view kept the keyboard, and the window got no keys. `the_keyboard_follows_the_focus` shows whether a newer
  version of the pull request still needs the fix.
- The pull request has moved on: from `bb68b0b1` it follows the mouse with a 16 ms timer, because GPUI's `main` no longer
  redraws on every vsync. 0.3.0 does, so this patch follows the mouse once per frame. For a later GPUI release take the
  newer version of the pull request.

### Answering a request to quit

GPUI ends the process as soon as macOS asks: from the Dock menu, from another app or at a log out. An app with unsaved
work can't stop it. `App::on_quit_requested` lets it answer. `true` quits, `false` keeps the app running and stops a log
out. `App::quit` never asks.

If the app is busy when macOS asks (a native menu or a dialog is running), the answer is no, and the callback runs as soon
as the app is free. The app quits then if the callback says so.

On Windows GPUI agrees to a log out by itself, and the callback isn't called.

### Backdrop blur

A translucent panel over text needs what is behind it blurred, or the text shows through. The patch is pull request 999,
eknis is the author, moved to 0.3.0 by hand.

- The blurred area is opaque. Over a native view the blur sees black, because the system puts the native view there after
  GPUI has drawn. The same goes for a place where a window with a transparent background has nothing painted.
- In a layer (`Window::paint_layer`) a blur splits the layer, like a native view does.
- The renderer of Linux is tested on macOS and Windows, where wgpu draws with Metal and Direct3D 12: the pixel tests run
  with it as well. I haven't looked at it on a Linux machine, because my apps run on macOS and Windows.

### Opening the app again

GPUI calls `Application::on_reopen` when a running app is opened again from the Dock, Finder or Spotlight, but only if no
window is on screen. macOS counts the windows of a hidden app as visible. It usually brings the app to the front by
itself. While the person works in another app it may keep that one in front, and then the window came back behind it. With
the patch the callback also runs when the app isn't the active one.

GPUI holds the app during the callback, so set a flag there and show the window from the app's own loop.

### Tests that depended on time

GPUI's pull request 348 at commit `7a328bd9`, Lukas Wirth is the author, without its change to `AGENTS.md`. Seven tests
slept to wait for other work or expected a sleep to end on time. On GitHub's macOS machine a sleep of 10 ms took 79 ms,
and the check that allowed 40 ms failed. Now the tests wait for each other and compare the order of events.

### Hover styles

GPUI applies a hover style twice per frame. Paint asks what is under the pointer now and decides the background. Layout
decides sizes and the text color that children inherit, and it read a flag that only mouse moves updated. When a list
scrolled, a key was pressed or an element had no hover style for a while, the flag kept its old value, and the text got
the hover color on a background without hover. Now paint corrects the flag and has the view laid out once more.

GPUI fixed it after 0.3.0 in pull requests 1276 (commit `941d56ef`, Veykril is the author) and 948 (commit `3b15555f`,
ignito-pg is the author). Both build on code that 0.3.0 doesn't have, so this patch is a smaller one. Its idea, to
correct the flag in paint, comes from the branch `fix/hover-styles-follow-hit-test` by francislavoie, at commit
`682fc720`.

- The frame in which the answer changes still has the old layout. The next one is right.
- A hover style that moves its element from under the pointer gets two corrections, then the element stays without hover
  until the pointer moves.
- A view drawn from the cache (`AnyView::cached`) isn't painted again, so it keeps its hover styles until something
  redraws it. Pull request 1276 covers that too.
- An element without an ID has no flag. Layout never applies its hover style, as before.

## Adding a patch

1. One patch is one commit with its tests. Put new code in new files where that works: a new file never conflicts.
2. Mark every file (section 4(b) of the license). A changed file starts with
   `Changed by Mykola Burakov for bcui; the git history has every change.` A new one starts with
   `Added to bcui by Mykola Burakov; not part of GPUI.` or names the pull request it is from.
3. For code from a pull request name the pull request, its commit and its author in the commit message and in the
   section below the table.
4. Add a row to the table above and a section with the reason and the limits. The condition in the row says from which
   release on GPUI may have its own answer to the problem.

## Moving to a new GPUI release

Move when GPUI Kit does. A patched crate is used only if its version is the one GPUI Kit asks for (`gpui = "=0.3.0"` in
1.2.0), so a fork that is ahead of GPUI Kit replaces nothing, and Cargo only warns that the patch was not used.

1. Fetch the release: `git fetch upstream tag v<new>`. Read its `RELEASE_NOTES.md` and compare it with the table of
   patches. For every patch whose condition is met, [choose which version stays](#a-patch-or-gpuis-own-version).
2. In `develop`, `git revert` every patch that gives way to GPUI's version, and every patch from a pull request that has
   a newer version fitting the release better. Start with the newest one: where a later patch touches the same lines, the
   revert of an earlier one stops on a conflict.
3. Put the files of the release on top of the previous `GPUI <old>` commit and merge them:

   ```sh
   old=$(git log -1 --format=%H --grep='^GPUI <old>$')
   git branch gpui-<new> $(git commit-tree 'v<new>^{tree}' -p $old -m 'GPUI <new>')
   git merge gpui-<new>
   ```

   A conflict is a place that both GPUI and a patch changed. `.github` stays mine:
   `git rm -rqf .github && git checkout HEAD -- .github`. So do `.gitattributes` and `.editorconfig`. The pre-commit
   hook refuses a file over 2 MB: one that came with the release gets a line in `.husky/large-files.txt`.
4. Add the newer versions of the patches taken out in step 2, a commit each, and the tests of those that gave way to
   GPUI's version. Change the versions in `package.json`, in `.github/README.md` and here. The one in `package.json`
   also names the commit that the coverage gate compares with.
5. Compare the crates in the new `Cargo.toml` with the list below. A new crate that GPUI Kit pulls in needs a line too:
   without it an app would build two copies of GPUI.
6. Run the checks below, push `develop` and wait until CI is green on macOS and Windows. Merge it into `main` through a
   pull request, wait for CI there too, then tag that commit and push the tag by its name.
7. Move the apps one by one: the version of GPUI Kit, the tag, `cargo update`, the third-party notices, the app's own
   build, and a look at its windows next to screenshots taken before the move.

### A patch or GPUI's own version

When a release solves the same problem as a patch, the tests of the patch decide which version stays.

1. Check out the release next to the fork: `git worktree add ../gpui-<new> v<new>`. Copy the tests of the patch there and
   run them on GPUI's code. Where a call has a new name or other arguments, change the call, never what the test expects.
2. All of them pass: GPUI's version stays. If it is worse for my apps in something the tests don't cover, such as speed,
   show that with a test or a measurement first, and write it into the section of the patch.
3. One of them fails: keep the patch, or take GPUI's version and add what it lacks as a smaller patch.

The revert of a patch takes its tests away too. Put them back as a commit of their own with a row in the table: they show
when a later release breaks what my apps rely on. A patch that only changes GPUI's tests has nothing to compare. It goes
once the release contains its commit.

Every patch has to be put on top again with each release, so keep one only where it is clearly better.

## Checks

`npm install` after cloning brings the Node tools and turns on the Git hooks. `npm run build` is the whole gate. It works
on macOS and on Windows, and CI runs it on both:

1. Prettier and the unslop check, over the files bcui adds. GPUI's files keep the form they have there, or every release
   would conflict with them: `.prettierignore` and `unslop.config.json` list mine.
2. rustfmt and Clippy with warnings as errors, over everything.
3. `cargo deny` (`deny.toml`): the licenses and the sources of all dependencies, for every platform GPUI has a backend
   for. The list of licenses is the one of my apps.
4. Vitest for `scripts/`, and the tests of the workspace.
5. The coverage gate, `scripts/coverage-check.mjs`: at least 80% of the lines that bcui adds to GPUI or changes in it have
   to run in the tests. macOS and Windows each judge the patches that run there.
6. A release build. On Windows it compiles the shaders the way apps ship them.

`npm run fix` repairs what the first two can repair by themselves.

The tools come with `cargo install cargo-deny cargo-llvm-cov cargo-nextest --locked`. The tests need
[cargo-nextest](https://nexte.st), as in GPUI's own CI: it gives every test a process of its own. GPUI's profiler keeps
its frames in one list per process, so under `cargo test` a frame of one test now and then gets into the measurement of
another. On macOS the Metal shaders are compiled at run time, so the Metal Toolchain isn't needed.

The hooks in `.husky` are those of my other repositories. Before a commit they look for files that got in by accident and
format what is staged. The first line of a message has to follow Conventional Commits. The commit `GPUI <version>` is
made with `git commit-tree`, which runs no hooks, and the messages that `git merge` and `git revert` write pass.

These tests cover the patches:

- `crates/gpui_platform/tests/native_view.rs` and `backdrop_blur.rs` draw a scene and compare pixels, on macOS with Metal
  and on Windows with Direct3D 11. The blur is drawn a second time by the renderer of Linux, which wgpu runs on Metal and
  Direct3D 12.
- `crates/gpui_platform_windows/tests/native_views.rs` opens a GPUI window with native views in it, and checks where they
  are and which window gets the mouse and the keyboard. The tests open windows for a moment, one of them under the
  cursor, and never move the mouse.
- `crates/gpui_platform_macos/tests/quit_request.rs` starts a real app and sends it the quit request that the Dock sends,
  `reopen.rs` next to it the request to open again.
- Unit tests next to the code: `scene.rs`, `style.rs`, `app/quit_request.rs`, `window/native_views.rs`, and the tests of
  hover styles in `elements/div.rs`.

Look at these by eye after moving to a new release:

- `native_view` on macOS: open the palette over the page, click a button under and next to it, scroll the page.
- `native_view_win32_edit` on Windows: the same with a text field, at 100% and 150% scaling.
- `backdrop_blur` on both.

### Windows from a Mac

Clippy for Windows needs the target and `llvm-rc`:

```sh
rustup target add x86_64-pc-windows-msvc
PATH="$PATH:$(brew --prefix llvm@21)/bin" cargo clippy --target x86_64-pc-windows-msvc \
    -p gpui -p gpui_platform_windows -p gpui_renderer_d3d11 --all-targets -- -D warnings
```

Such a build doesn't compile the HLSL, because `fxc.exe` runs on Windows only. vkd3d 1.19 or later compiles it on a Mac
or Linux (`vkd3d-compiler -x hlsl -b dxbc-tpf -e <entry point> -p vs_4_1`), all but the two sprite shaders that use
`SV_ClipDistance`. Replace that name in a copy of the file to get them too. With the results in `GPUI_SHADERS_DIR`, the
pixel tests built for `x86_64-pc-windows-gnu` run under Wine 10. The tests that need Windows fonts fail there.

## Connecting an app

All 18 crates have to come from the same place:

```toml
[patch.crates-io]
gpui = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui-macros = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_derive_refineable = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_http_client = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform_apple = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform_ios = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform_linux = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform_macos = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform_web = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform_windows = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_refineable = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_renderer_d3d11 = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_renderer_wgpu = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_scheduler = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_shared_string = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_sum_tree = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_util = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
```

To try a change to bcui in an app before it is tagged, replace the source with a path to the crate, for example
`gpui = { path = "../bcui/crates/gpui" }`. Five crates live in a folder with another name: `gpui-macros` in `gpui_macros`,
`gpui_http_client` in `http_client`, `gpui_refineable` in `refineable`, `gpui_derive_refineable` in
`refineable/derive_refineable`, `gpui_sum_tree` in `sum_tree`.

`cargo tree -i gpui` in the app must show one `gpui`, with bcui as its source.
