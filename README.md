# Sycamore App Framework
**[Live demo](https://jzlok.github.io/sycamore-app-framework/)**: the web build of this template, deployed to GitHub Pages on every push to `master` by [.github/workflows/pages.yml](.github/workflows/pages.yml).

This template should help get you started using Rust to develop standalone ([Tauri](https://v2.tauri.app/)) apps and web applications, both using [Sycamore](https://sycamore.dev/) for UI.

Note that Tauri doesn't insist on using Sycamore for its UI, nor even Rust for your frontend but that focus is the point of this template, which is the equivalent of a Rust, Tauri and Sycamore quickstart (although I am adding helper components over time).  It is a simple 'Hello World' and you will see where to put html into your view component in [src/app.rs](src/app.rs), demonstrating the most basic Sycamore programming right off the bat.

## Prerequisites
- [Rust](https://rustup.rs/) with the `wasm32-unknown-unknown` target: `rustup target add wasm32-unknown-unknown`
- [`trunk`](https://trunkrs.dev/): `cargo install trunk`
- [`tauri-cli`](https://tauri.app/): `cargo install tauri-cli`
- Optionally, [SCons](https://scons.org/) if you'd rather run `scons <target>` than the raw commands below: `pip install scons`

## Building and running
The repo is a two-crate workspace: the root crate is the Sycamore frontend (compiled to WASM via `trunk`), and `src-tauri/` is the Tauri desktop shell. You can drive both through the [SConstruct](SConstruct), or call `trunk`/`cargo tauri` directly — they do the same thing.

| What you want | SCons | Equivalent direct command |
|---|---|---|
| Frontend only, hot reload, in a browser | `scons web` | `trunk serve` |
| Full desktop app, dev mode | `scons app` | `cargo tauri dev` |
| Production frontend build (outputs to `dist/`) | `scons build-web` | `trunk build --release` |
| Production desktop app/installer | `scons build-app` | `cargo tauri build` |

`scons web` and `trunk serve` only run the Sycamore UI in a browser at `http://localhost:1420` — there's no Tauri window and no `invoke()`-backed commands, so anything that calls into the Rust backend (like the `greet` command) won't work there. Use `scons app` / `cargo tauri dev` to run the real desktop app, which starts `trunk serve` for you under the hood (see `beforeDevCommand` in `src-tauri/tauri.conf.json`).

`scons build-app` / `cargo tauri build` requires platform-specific bundling tools (e.g. WiX or NSIS on Windows) to produce an installer; see the [Tauri prerequisites guide](https://tauri.app/start/prerequisites/) if it fails.

You can also fall back to plain `cargo` for compilation checks without invoking trunk or tauri-cli:

```sh
cargo build -p sycamore-app-framework-ui --target wasm32-unknown-unknown  # frontend
cargo build -p sycamore-app-framework                                    # tauri backend
```

## Docking window layout
As an example of how to use this template comes with a basic docking window UI.

The UI is a menu bar over a dock of resizable panes, each holding a component such as a set of tabs, carried over from the Foundry editor in ferrite0. Drag a tab onto another pane's name bar, tab strip or centre to add it there as a tab, or, where its tabs allow it (`Tabs::tabs_become_panes`), onto an edge to make it a pane of its own; drag a pane by its name bar onto another pane's edge to move it there (panes go beside each other, never into one another, though a pane holding just one tab, its strip hidden, can drop that tab into tabs that take it); drop either on the arrows along the window's own edges to put it along that whole side; drag the dividers to resize; **View → Reset Layout** restores the starting arrangement.

These live in their own crates under `crates/`, so you can keep or drop each one:

| Crate | What it provides | Styles |
|---|---|---|
| [`tab`](crates/tab) | The `Tab` trait: a title, content, and optionally a custom label (`Tab::label`), a kind for panes' docking rules to name (`Tab::kind`), and whether it can be dragged (`Tab::movable`) | `crates/tab/tab.css` |
| [`cursor`](crates/cursor) | Set the mouse pointer for the whole page from anywhere (`set_cursor(Cursor::NotAllowed)`, `clear_cursor()`), or while a condition holds (`cursor_while`); it overrides the CSS under the pointer, and needs no CSS file | — |
| [`filedrop`](crates/filedrop) | Files dragged in from outside the window, such as from the desktop: a `FileDrop` says which files it takes, asked by their types while they're dragged (`FileDrop::accepts`, given `DraggedFiles`), what to do with them once dropped (each a `DroppedFile`, with its name, type, size and `text()`), and text to show while they're over it (`hint`, `refusal`). `window_file_drop` gives the whole window one; parts of the page can handle the drag events with their own (`FileDrop::over`, `FileDrop::drop`), in place of the window's. In Tauri, the window leaves file drops to the page (`"dragDropEnabled": false` in `src-tauri/tauri.conf.json`) | — |
| [`dock`](crates/dock) | `Dock`, `DockLayout` and `DockTree`: panes in resizable splits (depends on `tab`, `cursor` and `filedrop`). A pane holds one component or nothing: a `Component` (a name and any view) or `Tabs`, the component that holds tabs. `Pane` settings give it whether it can be moved by its name bar (`Pane::movable`), a closure saying which sides refuse moved panes, given the window edges it touches (so a rule can follow it as it moves) and whether the drop is beside the pane itself or along the window's edge (`Pane::refuse_panes`, `Beside`), and another for tabs dropped beside it (`Pane::refuse_tabs`), an optional name (which can hide while the pane holds something, or show the component's name instead) with its own tooltip, a tooltip for the pane, and one shown only while it's empty (`Pane::empty_tooltip`, or the empty tabs' own, `Tabs::empty_tooltip`); an empty pane shows its name in the middle, and a tab dropped into it gets `Tabs` there, unless the pane doesn't allow tabs (`Pane::allow_tabs`). `Tabs` settings give it a name, a description to show in the pane's middle while it has no tabs, a CSS class to restyle its tabs, which tab kinds may dock into it (`Docking::Any` / `Only` / `Except`; a tab's kind can change as the app runs, and a tab can take only tabs that name its kind, `Tab::listed_only`) and whether docking is on at all, hiding the tab strip for a lone tab, whether the pane closes when it has no tabs, whether that (or its name) shows at all (on by default), whether it goes by a lone tab's title instead of its name, a closure that hides the pane's name bar (given the tabs, so it can hide once one is docked), any view to show while it has no tabs (`Tabs::empty_view`), letting a tab dragged onto an edge become a pane of its own, which takes its name from the tab, hides its tab strip, closes once empty, and moves by its name bar like any pane, or back into tabs that take its tab (as does any pane whose strip is hidden for a lone tab it closes without) (`Tabs::tabs_become_panes`; off by default, when tabs only move between tabs), shaping the tabs of such panes, say to take any tab or none (`Tabs::new_panes`), callbacks for a tab leaving it (`Tabs::on_tab_left`, told where it went: `Went::OwnPane`, `OtherTabs` or `Closed`) or joining it (`Tabs::on_tab_joined`), and saying so when it won't take a dragged tab, with a message in its middle and a "not allowed" pointer (`Tabs::refusal`); `DockLayout::add_tab` adds a tab to a pane by its id, say from a button, and `DockLayout::open_panes` opens tabs in panes of their own beside one; a pane can take files dragged in from outside the window, in place of the window, shaded with its hint or refusal while they're over it (`Pane::file_drop`); a pane can open a context menu where it's right-clicked, in place of the browser's (`Pane::on_context_menu`); however small a pane is made, nothing in it spills over its neighbours (tabs that don't fit scroll sideways); a pane can have a toolbar on any side, part of its frame so it doesn't scroll: on top below its name bar and above its tabs, on the left and right beside its tabs, or at the bottom (`Pane::toolbar`; `toolbar-gap` and `toolbar-divider` space and group what's in it, styled after jzemu's panel bars); a `Component` can hide the bar too | `crates/dock/dock.css` |
| [`menu`](crates/menu) | `MenuBar`, `Menu` and `MenuItem`. An item shows text or any view you build for it, and `MenuItem::custom` adds free-form entries such as headings or controls (see the **Dialogs** menu). Items can be greyed out by app state (`enabled_when`), show a checkmark (`checked_when`) and carry tooltips, with a separate one while greyed out; `MenuItem::separator()` draws a divider. An open menu closes on a click outside the menu bar; the `sticky-menus` feature keeps it open instead. `ContextMenu` shows the same items where the pointer is, say on a right click (see the **Flexible** pane), closing on a pick, a click outside or Escape. Menus stay inside the window: a drop-down that would go past the right edge ends at its button's right instead, one too tall scrolls, and a context menu that would go past an edge opens on the other side of the pointer | `crates/menu/menu.css` |
| [`dialog`](crates/dialog) | `Dialog`: a modal with your own content and buttons, an optional title bar and × close button, optional close-on-outside-click and an `on_close` callback. See the **Dialogs** menu, whose examples show their own code | `crates/dialog/dialog.css` |
| [`widgets`](crates/widgets) | Small widgets: `Slider`, horizontal or vertical, with mouse, touch and keyboard control and an `on_change` callback (see the **View** menu, whose tooltip shows the code); `ScrollArea`, a box that scrolls vertically or horizontally and can keep to the end as content is added; and `Console`, lines of monospaced text you add to and clear through its `ConsoleText`, optionally scrolling. The Info pane holds a `Console` named Log, showing every recorded action (**View → Clear Log** empties it) | `crates/widgets/widgets.css` |

The app's own tabs and panes are in [src/tabs.rs](src/tabs.rs): add a `TabId` variant, give it a title and content in its `Tab` impl, then put it in a pane's `Tabs` in `default_layout`, where pane and tabs settings go too. The menus are built in [src/app.rs](src/app.rs). Tab content is rebuilt whenever the layout changes, so keep any long-lived state in context (signals) rather than inside a tab.

To drop a crate, remove it from `[dependencies]` in the root `Cargo.toml`, remove its `<link data-trunk rel="css">` from [index.html](index.html) and its uses in `src/`, and delete its folder. The crates' stylesheets take their colours from the custom properties defined at the top of [styles.css](styles.css).

## Visual Studio Code
There is a .vscode folder in this repository containing an extensions.json to assist in quicker setup for that environment.
