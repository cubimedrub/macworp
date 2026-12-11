use dioxus::prelude::*;

/// One organisation shown in [`SponsorLogos`].
struct Sponsor {
    /// Name, also the alternative text of the logo
    name: &'static str,
    /// Website the logo links to
    url: &'static str,
    /// The logo image
    logo: Asset,
    /// Height of the logo in pixels (the width follows from the aspect ratio)
    height: u32,
}

/// The organisations behind MAcWorP, in display order: the university and its units first,
/// then the network.
const SPONSORS: [Sponsor; 5] = [
    Sponsor {
        name: "Ruhr University Bochum",
        url: "https://www.rub.de",
        logo: asset!("/assets/sponsors/rub_logo.svg"),
        height: 56,
    },
    Sponsor {
        name: "CUBiMed.RUB, Core Unit Bioinformatics",
        url: "https://www.cubimed.ruhr-uni-bochum.de",
        logo: asset!("/assets/sponsors/cubimed_logo.png"),
        height: 48,
    },
    Sponsor {
        name: "Medical Bioinformatics, Ruhr University Bochum",
        url: "https://www.medbioinf.ruhr-uni-bochum.de",
        logo: asset!("/assets/sponsors/medbioinf_logo.png"),
        height: 56,
    },
    Sponsor {
        name: "Faculty of Medicine, Ruhr University Bochum",
        url: "https://www.medizin.ruhr-uni-bochum.de",
        logo: asset!("/assets/sponsors/med_faculty_logo.png"),
        height: 48,
    },
    Sponsor {
        name: "de.NBI, German Network for Bioinformatics Infrastructure",
        url: "https://www.denbi.de",
        logo: asset!("/assets/sponsors/denbi_logo.svg"),
        height: 48,
    },
];

/// The logos of the organisations behind MAcWorP, each linked to its website (opens in a new
/// tab). They sit on a white strip in both themes: the logos are dark blue on transparent and
/// would disappear on the dark theme, and their owners expect them on a light ground.
#[component]
pub fn SponsorLogos() -> Element {
    rsx! {
        div { class: "text-center my-4",
            small { class: "text-muted d-block mb-2", "MAcWorP is developed by and with" }
            div { class: "d-inline-flex flex-wrap justify-content-center align-items-center gap-4 bg-white rounded p-3",
                for sponsor in SPONSORS.iter() {
                    a {
                        key: "{sponsor.name}",
                        href: sponsor.url,
                        target: "_blank",
                        rel: "noopener noreferrer",
                        title: sponsor.name,
                        img {
                            src: sponsor.logo,
                            alt: sponsor.name,
                            style: "height: {sponsor.height}px; width: auto; max-width: 100%;",
                        }
                    }
                }
            }
        }
    }
}
