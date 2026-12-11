use dioxus::prelude::*;

/// The wide logo with the name: mark and "MAcWorP" on rub-blue, readable on any background.
const LOCKUP: Asset = asset!("/assets/macworp-lockup-on-dark.svg");
/// The square mark on rub-blue, for narrow places.
const MARK: Asset = asset!("/assets/macworp-mark.svg");

/// Which of the two logos to show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrandLogoVariant {
    /// Mark and name side by side (about 4:1)
    Lockup,
    /// Only the mark (5:3)
    Mark,
}

/// Properties of [`BrandLogo`].
#[derive(Clone, PartialEq, Props)]
pub struct BrandLogoProps {
    /// Which logo to show
    #[props(default = BrandLogoVariant::Lockup)]
    pub variant: BrandLogoVariant,
    /// Height in pixels; the width follows from the aspect ratio
    #[props(default = 40)]
    pub height: u32,
    /// Extra CSS classes (spacing)
    #[props(default)]
    pub class: String,
}

/// The MAcWorP logo as an image. It carries its own rub-blue background, so it looks the same in
/// the light and the dark theme.
///
/// # Arguments
/// * `variant` - lockup (mark and name) or the mark alone
/// * `height` - height in pixels
/// * `class` - extra CSS classes
#[component]
pub fn BrandLogo(props: BrandLogoProps) -> Element {
    let source = match props.variant {
        BrandLogoVariant::Lockup => LOCKUP,
        BrandLogoVariant::Mark => MARK,
    };
    rsx! {
        img {
            class: "{props.class}",
            src: source,
            alt: "MAcWorP",
            height: "{props.height}",
            style: "height: {props.height}px; width: auto;",
        }
    }
}
