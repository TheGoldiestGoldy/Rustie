# Rustie Agent Report: 2026-11-29 / Wave 1 B3 hover-help readout

> **Status:** Implemented. Checked under Xvfb at 1540 and 1280 px; owner hands-on check pending.
> **Workspace:** git worktree `lane-b`, branch `wave1/lane-b`.

## 1. What I implemented

| Area | Files | Change | Status |
| --- | --- | --- | --- |
| Readout | `crates/daw-ui/src/studio_hover_help.rs` (new), `studio.rs` | `HoverHelp` store resolved once per pass; LCD box (eg_lcd_backdrop, scanlines, LED), ember title + bone body on two wrapped mono lines, ellipsis when longer; idle hint | Working (tests, screenshots) |
| Sources | same | `Response::help(TITLE, body)`; `help_at` for painted canvas regions; `help_region` titles panels; plain `.on_hover_text` read back from egui's tooltip paint layer; bare buttons fall back to their painted label. Smallest hovered widget wins | Working (tests) |
| Tooltips | same | View menu and right-click: Readout / Tooltips / Both, saved to `~/.config/rustie/hover-help`. Readout mode hides floating tooltips unless the text was cut off or the readout is hidden | Working (test) |
| Top bar | `studio_views.rs` | Readout left of the scope at the scope's height; `TopBarMetrics` trims keys/LCDs/scope below ~1480 px; time signature moved into the tempo LCD (click 4/4) | Working (layout test) |
| Copy | `studio_*.rs` | Titled help for transport, top bar, menus, track headers, lanes, clips and edges, ruler, loop bracket, automation, Session grid, mixer strips, Library rows, editor tabs, piano roll, all device knobs (COMP + sidechain, EQ3/EQ8, reverbs, LNF-1) | Done |

## 2. Screenshots

`docs/screenshots/hover-help-readout-1540.png`, `docs/screenshots/hover-help-readout-1280.png`.

## 3. Verification

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`: passed.
- New tests: store keeps the latest text and clears after nothing is hovered; smallest widget wins; mode parsing and width clamp; plain tooltip, `.help` and bare label reach the readout and the floating copy is removed; top bar at 1100/1280/1366/1540/1920 px (readout between LCDs and scope, never overlapping, same height as the scope, hidden at 1100).

## 4. Limits

- Readout width is 185 px at 1280 and 238 px at 1540, so longer sentences are cut; their floating tooltip then appears after a short rest.
- egui keeps a hidden tooltip area under the previous widget for one frame; the readout holds its text and repaints once, so the switch can lag by a frame.
- Generic tooltips get a panel title (e.g. DEVICE), not a control name. Lane A panels can switch `.on_hover_text` to `.help` for titled copy.
