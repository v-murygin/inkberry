//! The one list of themes.

use minijinja::Environment;

/// How pages look.
pub struct Theme {
    pub name: &'static str,
    /// A template for its stylesheet, which adds to `parts.css`.
    css: &'static str,
    /// By the name that the stylesheet uses.
    pub font: &'static str,
    /// The file of the font.
    pub font_file: &'static [u8],
}

/// Embeds `themes/<name>.css` and a file of `fonts/`.
macro_rules! theme {
    ($name:literal, $font:literal, $file:literal) => {
        Theme {
            name: $name,
            css: include_str!(concat!("../../../themes/", $name, ".css")),
            font: $font,
            font_file: include_bytes!(concat!("../../../fonts/", $file)),
        }
    };
}

/// The first one is used until the user chooses.
pub static THEMES: &[Theme] = &[
    theme!("calendar", "Bitter", "Bitter.ttf"),
    theme!("colour", "Rubik", "Rubik.ttf"),
    theme!(
        "board",
        "Sofia Sans Extra Condensed",
        "SofiaSansExtraCondensed.ttf"
    ),
];

/// The first theme stands in for none and for one that is unknown.
pub fn find(name: Option<&str>) -> &'static Theme {
    let theme = THEMES.iter().find(|theme| Some(theme.name) == name);
    theme.unwrap_or(&THEMES[0])
}

pub fn names() -> Vec<&'static str> {
    THEMES.iter().map(|theme| theme.name).collect()
}

/// Refuses an unknown name.
pub fn check(name: &str) -> Result<(), String> {
    match names().contains(&name) {
        true => Ok(()),
        false => Err(format!(
            "no theme is called `{name}`, only {}",
            names().join(", ")
        )),
    }
}

/// Lets templates include `parts.css` and import `parts.html`, both in the look of the theme.
pub fn add_parts(env: &mut Environment, theme: &str) {
    for (name, source) in [
        ("parts.css", include_str!("../../../themes/parts.css")),
        ("parts.html", include_str!("../../../themes/parts.html")),
        ("theme.css", find(Some(theme)).css),
    ] {
        env.add_template(name, source)
            .expect("the parts of every theme are tested");
    }
}
