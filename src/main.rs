#![windows_subsystem = "windows"]
mod geometry;
mod model;
mod pricing;
mod storage;
mod ui;
use gpui::{prelude::*, *};
use gpui_component::Root;
#[cfg(test)]
use rust_decimal::Decimal as D;
use ui::Calc;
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
            ui::theme::apply(storage::light_theme(), cx);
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
