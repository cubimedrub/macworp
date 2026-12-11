# RUB design system

Corporate-design styling for web and desktop applications, based on the
[RUB brand portal](https://markenportal.ruhr-uni-bochum.de/). It is an overlay on **Bootstrap 5.3**
and provides:

- the RUB colours as a dark and a light theme,
- an application shell (viewport-high sidebar, burger drawer),
- the sizing rules for inline icons.

The markup is plain Bootstrap. There is no build step and no JavaScript. The design does not depend
on MAcWorP. Its visual source is the SVG wireframes in `docs/developers/wireframes/`.

| File | Purpose |
| --- | --- |
| `rub-design.css` | RUB colour tokens, both themes, Bootstrap overrides, app shell, icon sizing |
| `rub-theme-init.js` | Optional: applies the stored theme before the first paint (no flash) |
| `preview.html` | Showcase of the components in both themes (open it in a browser, no build) |
| `bootstrap.min.css` | Bootstrap 5.3.8 (MIT). Not stored in this folder: MAcWorP keeps it in `packages/ui_core/assets/`. It is `css/bootstrap.min.css` of the Bootstrap dist or the npm package |

## Integration

1. Link the two stylesheets, Bootstrap first:

   ```html
   <link rel="stylesheet" href="design/bootstrap.min.css">
   <link rel="stylesheet" href="design/rub-design.css">
   ```

   MAcWorP embeds both with `include_str!`, see `ui_core::components::DesignStyles`.
2. Set `data-bs-theme="dark"` (default) or `"light"` on `<html>`. `rub-theme-init.js` can be loaded
   synchronously in `<head>`; it reads the choice from `localStorage["theme"]` (`dark` / `light`).
3. The app shell keeps the document from scrolling:

   ```html
   <div class="shell">
     <nav class="shell-sidebar" data-bs-theme="dark">…</nav>
     <div class="d-flex flex-column flex-grow-1 shell-column"><main class="shell-main">…</main></div>
   </div>
   ```

   Only `.shell-main` scrolls, and only vertically. The sidebar is viewport high and rub-blue in
   both themes because of its own `data-bs-theme="dark"`. Below 768px the sidebar is a drawer
   opened by a burger button in a `.shell-topbar`, which toggles `data-open="true"` on the sidebar
   (see `preview.html`). `.shell-center` with `.shell-center-content` centres a single pane, e.g.
   a login page.

## Colours

The tokens of the corporate design are available as CSS variables (`--rub-blue`,
`--rub-light-blue`, …):

| Token | Hex | | Token | Hex |
| --- | --- | --- | --- | --- |
| `rub-blue` | `#003560` | | `rub-orange` / `-50` | `#FF7C5F` / `#FFDDD6` |
| `rub-white` | `#FFFFFF` | | `rub-yellow` / `-50` | `#FFDF41` / `#FFF3CD` |
| `rub-light-blue` / `-50` | `#66B3FB` / `#DCEBFB` | | `rub-green` / `-50` | `#37DE6F` / `#D3F7D4` |
| `rub-purple` / `-50` | `#BB97FF` / `#E9DCFB` | | `rub-pink-50` | `#FBDCF6` |
| `rub-rose` | `#F878DC` | | | |

The plot colours (`--rub-plot-light-blue #4296E9`, `-pink #E560C8`, `-red #E8613D`,
`-grey #899597`, `-green #18A748`) are for charts only, not for UI elements.

### Colour rule

Text is white on rub-blue, or rub-blue on white and on every accent. Accents are only used as
backgrounds, never as a text colour. The overlay enforces this:

- `btn-danger` and `btn-outline-danger` both render as an orange fill with blue text.
- `text-bg-*` badges and `alert-*` carry blue text.
- `text-danger`, `text-warning`, `text-success` and `text-info` are not coloured.
- The active menu entry is a light-blue fill.

### Bootstrap variables per theme

| Variable | Dark | Light |
| --- | --- | --- |
| `--bs-body-bg` (page) | `#003560` | `#FFFFFF` |
| card / dialog / list (`--rub-surface`) | `#0F416A` | `#FFFFFF` |
| input (`--rub-field`) | `#0A3B65` | `#FFFFFF` |
| `--bs-border-color` | `#406888` | `#A6B8C7` |
| `--bs-body-color` / `--bs-secondary-color` | `#FFFFFF` / `#BFCDD7` | `#003560` / `#406788` |
| primary (`--rub-primary`) + text | `#66B3FB` + rub-blue | `#003560` + white |
| focus ring | `#FFDF41` | `#66B3FB` |
| danger / success / warning / info / secondary | orange / green / yellow / purple-50 / purple-100 fills, blue text | same |

Surfaces, borders and muted text are tints of rub-blue (white overlays in the dark theme, rub-blue
at 6 / 35 / 75 % in the light theme). They are not part of the corporate colour list. They are
defined in the two theme blocks at the top of `rub-design.css`, so they can be changed or removed
there without touching anything else. Contrast should be checked against WCAG AA (4.5:1 for text,
3:1 for borders and focus indicators) whenever a value changes.

## Additions to Bootstrap

| Class | Purpose |
| --- | --- |
| `shell`, `shell-sidebar`, `shell-sidebar-collapsed`, `shell-main`, `shell-column`, `shell-topbar`, `shell-backdrop`, `shell-center`, `shell-center-content` | App shell with burger drawer, centred single pane |
| `icon`, `icon-spin` | Size (`1em`) and animation of inline SVG icons. The icons come from [Lucide](https://lucide.dev/): MAcWorP uses `dioxus-free-icons` with the `lucide` feature, wrapped by `ui_core::components::icon::Icon`; other stacks use the official Lucide package of their framework. Icons use `currentColor`, so they follow the text colour |
| `cursor-pointer`, `h-fit-content`, `h-min-100` | Small helpers |

Modals work without Bootstrap's JavaScript: `show` and an inline `display: block` are toggled on
`.modal`, and the overlay dims the page behind it.

## Conventions

- Plain Bootstrap markup; no hard-coded colours.
- Accents are backgrounds only (see the colour rule). Icon-only buttons need an `aria-label`.
- The focus ring is never removed. Labels sit above fields.
- Wide content (tables, logs, code) scrolls inside its own container, never the page.
