#![windows_subsystem = "windows"]
mod model;
mod pricing;
mod storage;
mod ui;
use gpui::{prelude::*, *};
use gpui_component::{Root, Theme, ThemeMode, scroll::ScrollbarMode};
#[cfg(test)]
use rust_decimal::Decimal as D;
use ui::{BG, BLUE, Calc, LINE, PANEL};
struct AppAssets;
impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if path == "app/icon.svg" {
            return Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icon.svg"
            ))));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        gpui_kit_assets::Assets.list(path)
    }
}
fn main() {
    gpui_platform::application()
        .with_assets(AppAssets)
        .run(|cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
            Theme::update(cx, |t| {
                t.font_size = px(14.);
                t.radius = px(4.);
                t.focus_ring = false;
                let c = &mut t.colors;
                c.background = rgb(BG).into();
                c.foreground = rgb(0xd8d8d3).into();
                c.input = rgb(0x40434b).into();
                c.border = rgb(LINE).into();
                c.ring = rgb(BLUE).into();
                c.popover = rgb(PANEL).into();
                c.popover_foreground = c.foreground;
                c.accent = rgb(0x3c3e42).into();
                c.accent_foreground = c.foreground;
                c.secondary = rgb(0x21232B).into();
                c.secondary_foreground = c.foreground;
                c.secondary_hover = c.accent;
                c.primary = rgb(0x123850).into();
                c.primary_hover = rgb(0x16496d).into();
                c.primary_foreground = rgb(0x83ceff).into();
                c.title_bar = rgb(0x303236).into();
                c.title_bar_border = rgb(0x404247).into();
                t.tokens.accordion = Hsla::from(rgb(PANEL)).into();
                t.tokens.button_secondary.background = rgb(0x292d36).into();
                t.tokens.button_secondary_hover.background = rgb(0x383e4a).into();
                t.tokens.button_secondary_active.background = rgb(0x222630).into();
            });
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let bounds = WindowBounds::centered(None, size(px(950.), px(800.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(bounds),
                    window_min_size: Some(size(px(380.), px(450.))),
                    app_owns_titlebar_drag: cfg!(target_os = "windows"),
                    titlebar: Some(TitlebarOptions {
                        appears_transparent: cfg!(target_os = "windows"),
                        title: Some("CNC Расчет".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |w, cx| {
                    let view = cx.new(|cx| Calc::new(w, cx));
                    cx.new(|cx| Root::new(view, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

#[cfg(test)]
mod tests;
