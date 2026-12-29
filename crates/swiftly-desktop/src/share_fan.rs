//! The pictures the support parts show: the looks' own app icons (`SupportLooks.picture`, `SupportLooks.fan`).

use swiftly_support::look::Look;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Cx, ImageId, Node};

/// The five icons of the fan, on the home page and in every row "Swiftly unterstützen"; the app's own in the middle.
const FAN: [Look; 5] = [
    Look::EMBER,
    Look::SUNSET,
    Look::ORIGINAL,
    Look::NEON_NIGHT,
    Look::AURORA,
];

/// [`FAN`] for icons `size` points large.
pub fn pictures(icons: &Icons, size: f32) -> Vec<ImageId> {
    FAN.iter().filter_map(|l| picture(icons, l, size)).collect()
}

/// The icon of one look.
pub fn picture(icons: &Icons, look: &Look, size: f32) -> Option<ImageId> {
    let (rgba, w, h) = crate::app_icon::look_tile_rgba(look.id)?;
    icons.picture_id(&format!("support.{}", look.id), rgba, *w, *h, size)
}

/// The name of the support page and of the rows that open it.
pub(crate) fn title() -> &'static str {
    swiftly_l10n::tr("Swiftly unterstützen")
}

/// The hint on the home page. `dealt`: the icons lie in their place; `open`: the pointer rests on it.
pub(crate) fn hint(cx: &Cx, icons: &Icons, wide: bool, dealt: bool, open: bool) -> Node {
    swiftly_ui::support::hint(
        cx,
        icons,
        &swiftly_ui::support::Hint {
            title: swiftly_l10n::tr("Swiftly ist kostenlos"),
            text: swiftly_l10n::tr("Wenn es dir gefällt, kannst du es freiwillig unterstützen."),
            button: swiftly_l10n::tr("Unterstützen"),
            icons: &pictures(icons, 76.0),
            close: swiftly_l10n::tr("Ausblenden"),
            wide,
            dealt,
            open,
            open_key: "ask.open",
            close_key: "ask.close",
            hover_key: "ask.hover",
        },
    )
}
