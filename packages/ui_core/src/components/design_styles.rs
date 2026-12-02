use dioxus::prelude::*;

/// Bootstrap 5.3.8 (MIT), committed in `assets/` so builds and the offline desktop app need no
/// CDN. `bootstrap.min.css` of the npm package, SHA-256
/// `d85327d99c7a3ee1f9b5d0500d1370acea3ad2db39c163c2f51f232baedbdede`.
const BOOTSTRAP_CSS: &str = include_str!("../../assets/bootstrap.min.css");

/// The RUB design: colours of both themes, app shell and icons, see `design/README.md`.
const RUB_DESIGN_CSS: &str = include_str!("../../../../design/rub-design.css");

/// Puts the stylesheets of the design system into the document head: Bootstrap first, then the
/// RUB overlay that re-colours it. Render once in the root component of an app.
#[component]
pub fn DesignStyles() -> Element {
    rsx! {
        document::Style { "{BOOTSTRAP_CSS}" }
        document::Style { "{RUB_DESIGN_CSS}" }
    }
}
